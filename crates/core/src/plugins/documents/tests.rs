use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use craft_plugin_host::documents::{DocumentAccess, DocumentError, Naming, Placing};
use tooncraft_engine::projfile;

use super::Projects;
use crate::Session;
use crate::library::{ProjectConfig, ProjectLibrary};
use crate::plugins::Plugins;
use crate::plugins::tests::{store, wait_for};

const STORAGE: &str = "io.github.artcraftandroid.storage-folder";

fn config(name: &str) -> ProjectConfig {
    ProjectConfig { name: name.into(), width: 32, height: 24, fps: 12, keyframing: false }
}

/// A library in `dir` holding only what a test makes in it (its demo project taken out).
fn library(dir: &Path) -> Arc<ProjectLibrary> {
    let library = ProjectLibrary::new(dir.to_string_lossy().into_owned());
    for d in library.documents() {
        std::fs::remove_file(&d.path).unwrap();
    }
    library
}

/// A project file of its own, called `name`, made in a library of its own.
fn project_file(scratch: &Path, name: &str) -> Vec<u8> {
    let other = library(&scratch.join(format!("made-{name}")));
    let path = other.create(config(name)).unwrap();
    std::fs::read(path).unwrap()
}

#[test]
fn plugins_list_write_out_and_bring_in_the_projects_as_the_projects_screen_has_them() {
    let dir = store("documents");
    let lib = library(&dir.join("projects"));
    let session = Session::new();
    let projects = Projects { library: Arc::clone(&lib), session: Some(Arc::downgrade(&session.shared)) };
    let cat = lib.create(config("Cat")).unwrap();
    // listed by the project's own id, as Share names it
    let listed = projects.list().unwrap();
    assert_eq!(listed.len(), 1);
    let first = listed[0].clone();
    assert_eq!((first.name.as_str(), first.file_name.as_str(), first.extension.as_str()), ("Cat", "Cat", "tsproj"));
    let id = projfile::peek(&std::fs::read(&cat).unwrap()).unwrap().id;
    assert_eq!(first.document, id);
    assert!(!first.open && first.stack.is_none());
    // opened and left as it was: the same revision; changed and saved: another
    session.open_project(cat.clone()).unwrap();
    assert!(projects.list().unwrap()[0].open);
    session.close_project().unwrap();
    assert_eq!(projects.list().unwrap()[0].revision, first.revision);
    session.open_project(cat.clone()).unwrap();
    session.add_layer();
    session.close_project().unwrap();
    let changed = projects.list().unwrap()[0].clone();
    assert_ne!(changed.revision, first.revision);
    assert_eq!(changed.document, id, "its id goes with it");
    // written out as Share hands it: the project file itself
    let out = dir.join("out.tsproj");
    let written = projects.export(Some(&id), "document", &out).unwrap();
    assert_eq!((written.revision.as_str(), written.extension.as_str()), (changed.revision.as_str(), "tsproj"));
    assert_eq!(std::fs::read(&out).unwrap(), std::fs::read(&cat).unwrap());
    assert!(matches!(projects.export(Some("nothing"), "document", &out), Err(DocumentError::NotFound(_))));
    assert!(matches!(projects.export(Some(&id), "png", &out), Err(DocumentError::Unsupported(_))));
    assert!(matches!(projects.export(None, "document", &out), Err(DocumentError::NotFound(_))), "none open");
    // brought in: new, under its own name; a second copy of one the library has, an id of its own
    let dog = dir.join("Dog.tsproj");
    std::fs::write(&dog, project_file(&dir, "Dog")).unwrap();
    let came = projects.import(&dog, "Dog.tsproj", Placing::New, Naming::AsItCame).unwrap();
    assert_eq!(came.name, "Dog");
    let again = projects.import(&out, "Cat.tsproj", Placing::Beside(&id), Naming::Suffixed("from folder")).unwrap();
    assert_eq!(again.name, "Cat (from folder)");
    assert_ne!(again.document, id);
    assert_eq!(projects.list().unwrap().len(), 3);
    // in another's place: that one goes, but not while it is open
    session.open_project(cat.clone()).unwrap();
    let busy = projects.import(&dog, "Dog.tsproj", Placing::Replace(&id), Naming::Named("Cat"));
    assert!(matches!(busy, Err(DocumentError::Busy(_))), "{busy:?}");
    session.close_project().unwrap();
    let replaced = projects.import(&dog, "Dog.tsproj", Placing::Replace(&id), Naming::Named("Cat")).unwrap();
    assert_eq!(replaced.name, "Cat");
    let listed = projects.list().unwrap();
    assert_eq!(listed.len(), 3, "{listed:?}");
    assert!(!listed.iter().any(|d| d.document == id), "the one replaced is gone");
    assert!(Path::new(&cat).is_file(), "under its file's name");
    // anything but a project file
    let text = dir.join("notes.txt");
    std::fs::write(&text, "hi").unwrap();
    let refused = projects.import(&text, "notes.txt", Placing::New, Naming::AsItCame);
    assert!(matches!(refused, Err(DocumentError::Unsupported(_))));
    std::fs::write(dir.join("fake.tsproj"), "not a project").unwrap();
    let refused = projects.import(&dir.join("fake.tsproj"), "fake.tsproj", Placing::New, Naming::AsItCame);
    assert!(matches!(refused, Err(DocumentError::Unsupported(_))));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The storage folder plugin the app comes with, its folder picked and every switch on.
fn storage_folder(dir: &Path, outside: &Path, lib: &Arc<ProjectLibrary>) -> (Arc<Plugins>, Arc<Session>) {
    let only: Vec<(&str, &[u8])> =
        crate::plugins::bundled::BUNDLED.iter().filter(|(n, _)| *n == "storage-folder").copied().collect();
    let plugins = Plugins::kept_in(Some(dir.to_path_buf()), &only);
    plugins.use_project_library(Arc::clone(lib));
    let session = Session::new();
    session.use_plugins(Arc::clone(&plugins));
    for switch in ["keep_artworks", "keep_videos", "bring_in"] {
        assert!(plugins.set_switch(format!("{STORAGE}.{switch}"), true), "{switch}");
    }
    let location = outside.to_string_lossy().into_owned();
    assert!(plugins.folder_picked(format!("{STORAGE}.folder"), Some(location), "Sync".into()));
    let started = Instant::now();
    assert_eq!(plugins.set_on(STORAGE.into(), true), None);
    assert!(wait_for(Duration::from_secs(30), || plugins.host(STORAGE).is_some_and(|h| h.idle())));
    println!(
        "storage-folder: started on the {:?} in {:.1} ms",
        craft_plugin_host::runtime::preferred(),
        started.elapsed().as_secs_f64() * 1000.0
    );
    (plugins, session)
}

#[test]
fn the_storage_folder_plugin_keeps_projects_and_videos_in_its_folder_and_brings_in_what_came() {
    let dir = store("storage-folder");
    let outside = dir.join("Sync");
    std::fs::create_dir_all(&outside).unwrap();
    let lib = library(&dir.join("projects"));
    let (plugins, session) = storage_folder(&dir.join("plugins"), &outside, &lib);
    let card = plugins.plugins().into_iter().find(|p| p.id == STORAGE).unwrap();
    assert_eq!(card.settings.len(), 4, "its folder and three switches: {:?}", card.settings);
    // a project saved and left: once its saves stop (sooner once it is left), written to the
    // folder as Share makes it, under its name
    let cat = lib.create(config("Cat")).unwrap();
    session.open_project(cat.clone()).unwrap();
    session.add_layer();
    assert!(session.save().unwrap());
    let saved = Instant::now();
    session.close_project().unwrap();
    let kept = outside.join("Cat.tsproj");
    assert!(wait_for(Duration::from_secs(30), || kept.is_file()), "the project written to the folder");
    println!("a project kept in the folder {:.1} s after its save", saved.elapsed().as_secs_f64());
    assert_eq!(std::fs::read(&kept).unwrap(), std::fs::read(&cat).unwrap());
    // a project file dropped in the folder (another device's): it comes in as the projects screen
    // opens, and the screen is told to look again
    let mut dog: Option<PathBuf> = None;
    std::fs::write(outside.join("Dog.tsproj"), project_file(&dir, "Dog")).unwrap();
    plugins.gallery_opened();
    assert!(wait_for(Duration::from_secs(30), || {
        dog = lib.documents().into_iter().find(|d| d.name == "Dog").map(|d| d.path);
        dog.is_some()
    }));
    assert!(wait_for(Duration::from_secs(10), || plugins.take_gallery_changed()), "the screen told");
    assert_eq!(lib.documents().len(), 2, "Cat stays as it was");
    // an animation's video exported: into the folder as well, under the name it was given
    let movie = dir.join("Cat walk.mp4");
    std::fs::write(&movie, b"a movie's bytes").unwrap();
    plugins.exported("Cat", &movie, "Cat walk.mp4", "video/mp4", false);
    let put = outside.join("Cat walk.mp4");
    assert!(wait_for(Duration::from_secs(20), || put.is_file()), "the video put in the folder");
    assert_eq!(std::fs::read(&put).unwrap(), b"a movie's bytes");
    // the copy handed to it let go of once taken
    let exports = dir.join("plugins").join(STORAGE).join(crate::plugins::package::DATA).join("exports");
    assert!(wait_for(Duration::from_secs(10), || std::fs::read_dir(&exports).map_or(true, |d| d.count() == 0)));
    plugins.stop_all();
    let _ = std::fs::remove_dir_all(&dir);
}
