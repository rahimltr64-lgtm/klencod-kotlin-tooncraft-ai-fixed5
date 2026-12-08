use super::*;

#[test]
fn markers_are_read_and_written_as_clip_records_keep_them() {
    let v = json!([
        {"v": 1, "s": 3, "e": 7, "cm": "walk", "cl": {"r": 1.0, "g": 0.5, "b": 0.0}, "l": true},
        {"v": 1, "s": 9, "e": 9, "cm": "", "cl": null},
        // sharing frame 5 with the first, or holding no frame: left out
        {"v": 1, "s": 5, "e": 6, "cm": "x"},
        {"v": 1, "cm": "no frames"},
        // a last frame before the first: one frame
        {"v": 1, "s": 12, "e": 2}
    ]);
    let ms = read_all(Some(&v));
    assert_eq!(ms.len(), 3);
    assert_eq!((ms[0].start, ms[0].end, ms[0].comment.as_str(), ms[0].looped), (3, 7, "walk", true));
    assert_eq!(ms[0].colour, Some(Rgba::new(1.0, 0.5, 0.0, 1.0)));
    assert_eq!((ms[1].colour, ms[1].looped, (ms[2].start, ms[2].end)), (None, false, (12, 12)));
    // written back: `l` only when on, no colour as null
    assert_eq!(ms[1].json(), json!({"v": 1, "s": 9, "e": 9, "cm": "", "cl": null}));
    assert_eq!(ms[0].json()["l"], json!(true));
    assert_eq!(FrameMarker::read(&ms[0].json()), Some(ms[0].clone()));
    // sorted by their first frame; new ones fit only where no frame is taken
    let mut list = ms.clone();
    list.insert(0, FrameMarker::at(20));
    assert_eq!(by_start(&list), vec![1, 2, 3, 0]);
    assert!(fits(&list, 9, &FrameMarker::at(8)) && !fits(&list, 9, &FrameMarker::at(7)));
    assert!(fits(&list, 1, &FrameMarker { start: 2, end: 8, ..FrameMarker::at(2) }));
    assert!(!fits(&list, 9, &FrameMarker { start: 0, ..FrameMarker::at(1) }));
}

fn keyed(keys: &Keyframes) -> Vec<(i64, i64, EaseKind)> {
    keys.channel(TIME)
        .map(|c| {
            c.keys
                .iter()
                .map(|k| match k.value {
                    KeyValue::Int(v) => (k.frame, v, k.easing.kind),
                    _ => (k.frame, -1, k.easing.kind),
                })
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn a_picked_marker_keys_the_time_to_play_it_from_the_current_frame() {
    // a marker 3–7 picked at frame 1 (the layer's): 3 there running on to 7 four frames later, held
    let mut k = Keyframes::default();
    let m = FrameMarker { start: 3, end: 7, ..FrameMarker::at(3) };
    pick(&mut k, 1, &m);
    assert_eq!(keyed(&k), [(1, 3, EaseKind::Linear), (5, 7, EaseKind::Hold)]);
    // picked again later over keys in its way: those between go, the others stay
    let c = k.channel_mut(TIME, INT).unwrap();
    c.set(12, KeyValue::Int(40), &Easing::default());
    c.set(14, KeyValue::Int(41), &Easing::default());
    c.set(20, KeyValue::Int(50), &Easing::default());
    pick(&mut k, 10, &FrameMarker { looped: true, ..m.clone() });
    assert_eq!(
        keyed(&k),
        [
            (1, 3, EaseKind::Linear),
            (5, 7, EaseKind::Hold),
            (10, 3, EaseKind::Linear),
            (14, 7, EaseKind::Loop),
            (20, 50, EaseKind::Linear)
        ]
    );
    // one frame: a held key alone; two frames looped: held all the same (it needs n ≥ 2)
    let mut k = Keyframes::default();
    pick(&mut k, 0, &FrameMarker::at(9));
    assert_eq!(keyed(&k), [(0, 9, EaseKind::Hold)]);
    let mut k = Keyframes::default();
    pick(&mut k, 0, &FrameMarker { start: 4, end: 5, looped: true, ..FrameMarker::at(4) });
    assert_eq!(keyed(&k), [(0, 4, EaseKind::Linear), (1, 5, EaseKind::Hold)]);
}
