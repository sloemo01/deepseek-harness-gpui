//! In a process of its own: the folder is set once for the whole process.
use dsh_session_working_directory::plugin::{launch_directory, set_launch_directory};

#[test]
fn a_session_without_a_folder_starts_in_the_named_one() {
    let started_in = std::env::current_dir().unwrap();
    assert_eq!(launch_directory(), started_in.to_string_lossy());
    set_launch_directory(std::path::Path::new("relative"));
    assert_eq!(launch_directory(), started_in.to_string_lossy(), "only an absolute folder");
    let profile = std::env::temp_dir().join("profiles/desktop");
    set_launch_directory(&profile);
    set_launch_directory(&started_in);
    assert_eq!(launch_directory(), profile.to_string_lossy(), "the first one stays");
    assert_eq!(std::env::current_dir().unwrap(), started_in, "the process stays where it is");
}
