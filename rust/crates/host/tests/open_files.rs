//! Changes this process's own limit, so it has a test binary to itself.
#![cfg(unix)]

use dsh_host::open_files::raise_open_file_limit;

#[test]
fn a_process_started_with_256_files_can_open_a_thousand() {
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: `limit` is valid for both calls.
    unsafe {
        assert_eq!(libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit), 0);
        limit.rlim_cur = 256;
        assert_eq!(libc::setrlimit(libc::RLIMIT_NOFILE, &limit), 0);
    }
    let open = || {
        (0..1_000)
            .map(|_| std::fs::File::open("/dev/null"))
            .collect::<Result<Vec<_>, _>>()
    };
    assert!(open().is_err());

    let raised = raise_open_file_limit().unwrap();

    assert!(raised >= 1_024, "{raised}");
    assert_eq!(open().unwrap().len(), 1_000);
    assert_eq!(raise_open_file_limit().unwrap(), raised);
}
