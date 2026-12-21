use super::*;
use std::io::Cursor;

const PASSPHRASE: &str = "correct horse";

struct Place {
    _dir: tempfile::TempDir,
    registry: Registry,
    course: Course,
    out: PathBuf,
}

/// A course with a picture, a feedback PDF, a scan and a score.
fn place() -> Place {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let registry = Registry::open(&base.join("home")).unwrap();
    registry
        .set_default_parent(Some(&base.join("courses")))
        .unwrap();
    let details = CourseDetails {
        number: "CS 146".into(),
        name: Some("Data: Structures".into()),
        term: Some("fall".into()),
        year: Some(2026),
    };
    let course = Course::open(&registry.create(&details, None).unwrap().path).unwrap();
    // Assets are named by their content's SHA-256, as the app names them.
    let picture = format!("assets/{}.png", crate::template::sha256_hex(b"picture"));
    let gone = format!("assets/{}.png", "b".repeat(64));
    let state = course.root().join(OWN_FOLDER);
    let scan = "assignments/quiz/.gradercraft/scans/one";
    for (name, text) in [
        (picture.as_str(), "picture"),
        (&format!("assets/{}.png", "c".repeat(64)), "unused"),
        ("feedback/quiz/1/2.pdf", "feedback"),
        (&format!("{scan}/batch.json"), "{}"),
        (&format!("{scan}/original.pdf"), "scan"),
        (&format!("{scan}/pages/1.png"), "made again"),
    ] {
        let path = state.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    course
        .write(|db| {
            db.execute_batch(&format!(
                "INSERT INTO settings VALUES ('pictures', '\"{picture}\" \"{gone}\"');
                 INSERT INTO settings VALUES ('pdf', 'feedback/quiz/1/2.pdf');
                 INSERT INTO assignments VALUES ('quiz', '=Quiz, 1', '');"
            ))?;
            Ok(())
        })
        .unwrap();

    let out = base.join("out");
    std::fs::create_dir(&out).unwrap();
    Place {
        _dir: dir,
        registry,
        course,
        out,
    }
}

fn saved(place: &Place, passphrase: Option<&str>) -> SavedCopy {
    save(place.course.root(), &place.out, passphrase, &|_| {}).unwrap()
}

/// Nothing half made is left beside the courses.
fn courses(place: &Place) -> usize {
    std::fs::read_dir(place.registry.default_parent())
        .unwrap()
        .count()
}

#[test]
fn a_locked_copy_opens_as_a_new_course_with_everything() {
    let place = place();
    let copy = saved(&place, Some(PASSPHRASE));
    let name = copy
        .path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert!(name.starts_with("CS 146 Data Structures – 20"), "{name}");
    assert!(name.ends_with(SUFFIX));
    assert!(copy.encrypted);
    assert_eq!(copy.missing, [format!("assets/{}.png", "b".repeat(64))]);
    assert_eq!(std::fs::read_dir(&place.out).unwrap().count(), 1);
    let bytes = std::fs::read(&copy.path).unwrap();
    assert!(!bytes.windows(8).any(|w| w == b"manifest"));

    let opened = open_as_course(&place.registry, &copy.path, &name, Some(PASSPHRASE)).unwrap();
    assert_ne!(opened.id, place.course.info().unwrap().id);
    assert_ne!(opened.path, place.course.root());
    assert_eq!(opened.course, place.course.info().unwrap().course);
    let course = Course::open(&opened.path).unwrap();
    assert_eq!(
        course.assignments().unwrap(),
        place.course.assignments().unwrap()
    );
    let state = opened.path.join(OWN_FOLDER);
    let read = |name: &str| std::fs::read_to_string(state.join(name)).ok();
    assert_eq!(
        read(&format!(
            "assets/{}.png",
            crate::template::sha256_hex(b"picture")
        ))
        .as_deref(),
        Some("picture")
    );
    assert_eq!(read("feedback/quiz/1/2.pdf").as_deref(), Some("feedback"));
    let scan = "assignments/quiz/.gradercraft/scans/one";
    assert_eq!(
        read(&format!("{scan}/original.pdf")).as_deref(),
        Some("scan")
    );
    // Unused and made-again files stay out.
    assert_eq!(read(&format!("assets/{}.png", "c".repeat(64))), None);
    assert_eq!(read(&format!("{scan}/pages/1.png")), None);
    assert_eq!(courses(&place), 2);
}

#[test]
fn a_wrong_or_missing_passphrase_opens_nothing() {
    let place = place();
    let copy = saved(&place, Some(PASSPHRASE));
    let open = |passphrase| open_as_course(&place.registry, &copy.path, "x", passphrase);
    assert!(matches!(open(None), Err(CopyError::PassphraseNeeded)));
    let wrong = open(Some("correct horses")).unwrap_err();
    assert_eq!(
        wrong.to_string(),
        "Wrong passphrase, or the copy has been damaged or changed."
    );
    assert_eq!(courses(&place), 1);
}

#[test]
fn an_unlocked_copy_is_a_zip_people_can_read() {
    let place = place();
    let copy = saved(&place, None);
    assert!(!copy.encrypted);
    let mut zip = ZipArchive::new(File::open(&copy.path).unwrap()).unwrap();
    let mut text = String::new();
    zip.by_name(README)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    assert!(text.contains("CS 146 Fall 2026"));
    open_as_course(&place.registry, &copy.path, "x", None).unwrap();
}

#[test]
fn a_copy_is_never_saved_over_a_file_or_inside_the_course() {
    let place = place();
    let copy = saved(&place, None);
    let before = std::fs::read(&copy.path).unwrap();
    let again = save(place.course.root(), &place.out, None, &|_| {}).unwrap_err();
    assert!(again.to_string().contains("already exists"), "{again}");
    assert_eq!(std::fs::read(&copy.path).unwrap(), before);
    let inside = save(place.course.root(), place.course.root(), None, &|_| {}).unwrap_err();
    assert!(inside.to_string().contains("outside"), "{inside}");
}

/// The entries of an unlocked copy, changed by `change` and zipped again.
fn changed(
    copy: &SavedCopy,
    change: impl FnOnce(&mut BTreeMap<String, Vec<u8>>, &mut serde_json::Value),
) -> Vec<u8> {
    let mut zip = ZipArchive::new(File::open(&copy.path).unwrap()).unwrap();
    let mut files = BTreeMap::new();
    for index in 0..zip.len() {
        let mut file = zip.by_index(index).unwrap();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).unwrap();
        files.insert(file.name().unwrap().into_owned(), bytes);
    }
    let mut manifest = serde_json::from_slice(&files.remove(MANIFEST).unwrap()).unwrap();
    change(&mut files, &mut manifest);
    files.insert(MANIFEST.into(), serde_json::to_vec(&manifest).unwrap());
    let mut out = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in files {
        out.start_file(name, SimpleFileOptions::default()).unwrap();
        out.write_all(&bytes).unwrap();
    }
    out.finish().unwrap().into_inner()
}

#[test]
fn a_changed_unsafe_or_newer_copy_is_refused_and_leaves_nothing() {
    let place = place();
    let copy = saved(&place, None);
    let database = format!("course/{DATABASE}");
    let listed = |bytes: &[u8]| {
        let mut sink = std::io::sink();
        serde_json::to_value(copy_measured(&mut &bytes[..], &mut sink).unwrap()).unwrap()
    };
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("NotACopy", b"not a zip".to_vec()),
        (
            "does not match",
            changed(&copy, |files, _| {
                files.get_mut(&database).unwrap().push(0);
            }),
        ),
        (
            "NotACopy",
            changed(&copy, |files, _| {
                files.insert("course/.gradercraft/extra".into(), vec![1]);
            }),
        ),
        (
            "NotACopy",
            changed(&copy, |files, manifest| {
                let name = "course/.gradercraft/../../../evil";
                files.insert(name.into(), vec![1]);
                manifest["files"][name] = listed(&[1]);
            }),
        ),
        (
            "Newer",
            changed(&copy, |_, manifest| manifest["format"] = 2.into()),
        ),
        (
            "NotACopy",
            changed(&copy, |_, manifest| manifest["app"] = "other".into()),
        ),
        (
            "cannot be read",
            changed(&copy, |files, manifest| {
                files.insert(database.clone(), b"not a database".repeat(99));
                manifest["files"][&database] = listed(&files[&database]);
            }),
        ),
        (
            "free space",
            changed(&copy, |_, manifest| {
                manifest["files"][&database]["size"] = (u64::MAX / 2).into();
            }),
        ),
    ];
    for (number, (expected, bytes)) in cases.into_iter().enumerate() {
        let path = place.out.join("bad");
        std::fs::write(&path, bytes).unwrap();
        let e = open_as_course(&place.registry, &path, "x", None).unwrap_err();
        assert!(
            format!("{e:?} {e}").contains(expected),
            "case {number}: {e:?}"
        );
        assert_eq!(courses(&place), 1, "case {number}");
    }
}

/// Add `name` with `bytes` to a copy's files and its manifest, as a copy
/// made elsewhere could.
fn planted(
    files: &mut BTreeMap<String, Vec<u8>>,
    manifest: &mut serde_json::Value,
    name: &str,
    bytes: &[u8],
) {
    let record = copy_measured(&mut &bytes[..], &mut std::io::sink()).unwrap();
    manifest["files"][name] = serde_json::to_value(record).unwrap();
    files.insert(name.into(), bytes.to_vec());
}

#[test]
fn a_copy_with_a_file_the_app_does_not_make_is_refused_and_leaves_nothing() {
    let place = place();
    let copy = saved(&place, None);
    let page = b"<script>alert(1)</script>".as_slice();
    let hash = crate::template::sha256_hex(page);
    let not_made = "does not make";
    let cases: Vec<(&str, String, &str)> = vec![
        (
            "an HTML page",
            format!("{STATE}assets/{hash}.html"),
            not_made,
        ),
        (
            "an SVG drawing",
            format!("{STATE}assets/{hash}.svg"),
            not_made,
        ),
        (
            "a hand-named file",
            format!("{STATE}assets/x.html"),
            not_made,
        ),
        (
            "a PDF named by another file's hash",
            format!("{STATE}assets/{}.pdf", "a".repeat(64)),
            "does not match its name",
        ),
        (
            "a file beside the assets",
            format!("{STATE}page.html"),
            not_made,
        ),
        (
            "a file outside the course",
            "Readable/page.html".into(),
            not_made,
        ),
        (
            "a name that climbs out",
            format!("{STATE}assets/../{hash}.png"),
            "NotACopy",
        ),
        (
            "an extra scan file",
            format!("{STATE}assignments/quiz/.gradercraft/scans/one/page.html"),
            not_made,
        ),
    ];
    for (what, name, expected) in cases {
        let bytes = changed(&copy, |files, manifest| {
            planted(files, manifest, &name, page);
        });
        let path = place.out.join("planted");
        std::fs::write(&path, bytes).unwrap();
        let e = open_as_course(&place.registry, &path, "x", None).unwrap_err();
        assert!(format!("{e:?} {e}").contains(expected), "{what}: {e:?}");
        assert_eq!(courses(&place), 1, "{what}");
    }

    // A PDF whose name is its own hash, as the app makes them, opens.
    let bytes = changed(&copy, |files, manifest| {
        planted(files, manifest, &format!("{STATE}assets/{hash}.pdf"), page);
    });
    let path = place.out.join("named");
    std::fs::write(&path, bytes).unwrap();
    let opened = open_as_course(&place.registry, &path, "x", None).unwrap();
    assert!(
        opened
            .path
            .join(OWN_FOLDER)
            .join(format!("assets/{hash}.pdf"))
            .is_file()
    );
}

#[test]
fn a_copy_holding_a_link_is_refused() {
    let place = place();
    let copy = saved(&place, None);
    let mut zip = ZipArchive::new(File::open(&copy.path).unwrap()).unwrap();
    let mut text = Vec::new();
    zip.by_name(MANIFEST)
        .unwrap()
        .read_to_end(&mut text)
        .unwrap();
    let mut manifest: serde_json::Value = serde_json::from_slice(&text).unwrap();
    let mut out = ZipWriter::new(Cursor::new(Vec::new()));
    for index in 0..zip.len() {
        let entry = zip.by_index_raw(index).unwrap();
        if entry.name().unwrap() != MANIFEST {
            out.raw_copy_file(entry).unwrap();
        }
    }
    // A link named as an asset, listed in the manifest with the size and
    // hash of what it holds (its target), so only its kind gives it away.
    let target = b"/etc/passwd";
    let record = copy_measured(&mut &target[..], &mut std::io::sink()).unwrap();
    let name = format!("{STATE}assets/{}.png", record.sha256);
    manifest["files"][&name] = serde_json::to_value(record).unwrap();
    out.add_symlink(&name, "/etc/passwd", SimpleFileOptions::default())
        .unwrap();
    out.start_file(MANIFEST, SimpleFileOptions::default())
        .unwrap();
    out.write_all(&serde_json::to_vec(&manifest).unwrap())
        .unwrap();
    let path = place.out.join("linked");
    std::fs::write(&path, out.finish().unwrap().into_inner()).unwrap();
    let e = open_as_course(&place.registry, &path, "x", None).unwrap_err();
    assert!(e.to_string().contains("link or folder"), "{e:?}");
    assert_eq!(courses(&place), 1);
}

#[test]
fn a_newer_course_in_a_copy_is_refused() {
    let place = place();
    let copy = saved(&place, None);
    let path = place.out.join("newer");
    let bytes = changed(&copy, |files, manifest| {
        let name = format!("course/{DATABASE}");
        let database = place.out.join("db");
        std::fs::write(&database, &files[&name]).unwrap();
        rusqlite::Connection::open(&database)
            .unwrap()
            .pragma_update(None, "user_version", VERSION + 1)
            .unwrap();
        let changed = std::fs::read(&database).unwrap();
        let record = copy_measured(&mut &changed[..], &mut std::io::sink()).unwrap();
        manifest["files"][&name] = serde_json::to_value(record).unwrap();
        files.insert(name, changed);
    });
    std::fs::write(&path, bytes).unwrap();
    assert!(matches!(
        open_as_course(&place.registry, &path, "x", None),
        Err(CopyError::Newer)
    ));
}

#[test]
fn names_and_cells_are_safe() {
    let course = |number: &str| CourseDetails {
        number: number.into(),
        name: None,
        term: None,
        year: None,
    };
    assert_eq!(
        copy_name(&course("../a\\b:c"), "2026-12-18"),
        "a b c – 2026-12-18.gradercraft-copy"
    );
    assert_eq!(
        copy_name(&course(" . "), "2026-12-18"),
        "Course – 2026-12-18.gradercraft-copy"
    );
    assert_eq!(csv_text("=1+1"), "'=1+1");
    assert_eq!(csv_text("Li, \"Al\""), "\"Li, \"\"Al\"\"\"");
    for name in ["/a", "a//b", "a/../b", "./a", "a\\b", "C:a", ""] {
        assert!(!safe_name(name), "{name}");
    }
    assert!(safe_name("course/.gradercraft/assets/a.png"));
}
