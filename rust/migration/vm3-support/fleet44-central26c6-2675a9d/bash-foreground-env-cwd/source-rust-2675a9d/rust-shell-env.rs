# rust candidate 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1 rust/crates/shell/shell-env/src/units/u114a/mod.rs lines 1-260
     1	use dsh_prelude::serde::{Deserialize, Serialize};
     2	use dsh_shell_shell::units::u109b::{DSH_ENV_PREFIX, ManagedEnvironment};
     3	use std::{
     4	    collections::BTreeMap,
     5	    ffi::OsString,
     6	    fmt,
     7	    path::{Path, PathBuf},
     8	    sync::{Arc, Mutex, Weak},
     9	};
    10	
    11	/// Plugin export name of the TypeScript oracle.
    12	pub const NAME: &str = "shell-env";
    13	/// The oracle plugin has no injected services.
    14	pub const INJECT: &[&str] = &[];
    15	/// Environment variable that overrides the default harness home.
    16	pub const DSH_HOME_ENV: &str = "DSH_HOME";
    17	/// Built-in managed shell marker key.
    18	pub const DSH_SHELL_KEY: &str = "DSH_SHELL";
    19	/// Built-in session identifier key.
    20	pub const DSH_SESSION_ID_KEY: &str = "DSH_SESSION_ID";
    21	/// Built-in profile-name key.
    22	pub const DSH_PROFILE_KEY: &str = "DSH_PROFILE";
    23	/// Built-in profile-directory key.
    24	pub const DSH_PROFILE_DIR_KEY: &str = "DSH_PROFILE_DIR";
    25	/// Built-in installation-directory key.
    26	pub const DSH_INSTALL_DIR_KEY: &str = "DSH_INSTALL_DIR";
    27	/// Built-in Node executable key.
    28	pub const DSH_NODE_EXECUTABLE_KEY: &str = "DSH_NODE_EXECUTABLE";
    29	
    30	const RESERVED: &[&str] = &[
    31	    DSH_HOME_ENV,
    32	    DSH_SHELL_KEY,
    33	    DSH_SESSION_ID_KEY,
    34	    DSH_PROFILE_KEY,
    35	    DSH_PROFILE_DIR_KEY,
    36	    DSH_INSTALL_DIR_KEY,
    37	    DSH_NODE_EXECUTABLE_KEY,
    38	];
    39	
    40	pub fn resolve_home(
    41	    configured: Option<&Path>,
    42	    environment: Option<&str>,
    43	    home: &Path,
    44	    cwd: &Path,
    45	) -> PathBuf {
    46	    let path = configured
    47	        .map(Path::to_path_buf)
    48	        .or_else(|| {
    49	            environment
    50	                .filter(|value| !value.trim().is_empty())
    51	                .map(PathBuf::from)
    52	        })
    53	        .unwrap_or_else(|| home.join(".dsh"));
    54	    let path = expand_home_path(&path, home);
    55	    let path = cwd.join(path);
    56	    let mut normalized = PathBuf::new();
    57	    for component in path.components() {
    58	        match component {
    59	            std::path::Component::ParentDir => {
    60	                normalized.pop();
    61	            }
    62	            std::path::Component::CurDir => {}
    63	            component => normalized.push(component),
    64	        }
    65	    }
    66	    normalized
    67	}
    68	
    69	/// Expand exactly the tilde prefixes supported by the oracle: `~`, `~/`, and
    70	/// `~\`. Other strings beginning with `~` remain ordinary relative paths.
    71	fn expand_home_path(path: &Path, home: &Path) -> PathBuf {
    72	    let text = path.as_os_str().to_string_lossy();
    73	    if text == "~" {
    74	        home.to_path_buf()
    75	    } else if let Some(rest) = text.strip_prefix("~/").or_else(|| text.strip_prefix("~\\")) {
    76	        home.join(rest)
    77	    } else {
    78	        path.to_path_buf()
    79	    }
    80	}
    81	
    82	/// Compare the ASCII key alphabet as Node's default ICU `localeCompare` does:
    83	/// `_` sorts before digits, digits before uppercase letters. Registration
    84	/// restricts keys to exactly this alphabet, making the comparator total for
    85	/// every legal environment key.
    86	fn compare_env_keys(left: &str, right: &str) -> std::cmp::Ordering {
    87	    fn rank(byte: u8) -> u8 {
    88	        match byte {
    89	            b'_' => 0,
    90	            b'0'..=b'9' => byte - b'0' + 1,
    91	            b'A'..=b'Z' => byte - b'A' + 11,
    92	            _ => u8::MAX,
    93	        }
    94	    }
    95	    left.bytes().map(rank).cmp(right.bytes().map(rank))
    96	}
    97	
    98	/// Runtime configuration of the shell-env plugin.
    99	#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
   100	#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
   101	pub struct Config {
   102	    /// Harness home override exposed as `DSH_HOME`.
   103	    #[serde(default, skip_serializing_if = "Option::is_none")]
   104	    pub dsh_home: Option<String>,
   105	}
   106	
   107	/// Model-visible metadata for one managed `DSH_*` environment variable.
   108	#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
   109	#[serde(crate = "dsh_prelude::serde")]
   110	pub struct BashEnvVariable {
   111	    /// Concise description of the environment fact represented by the variable.
   112	    pub description: String,
   113	}
   114	
   115	/// One complete plugin contribution: stable name, declared keys, and resolver.
   116	pub struct BashEnvContributor {
   117	    /// Stable contributor name used in diagnostics and duplicate detection.
   118	    pub name: String,
   119	    /// Complete set of `DSH_*` keys this contributor may return, mapped to metadata.
   120	    pub variables: BTreeMap<String, BashEnvVariable>,
   121	    /// Per-execution resolver. It may return only keys declared in `variables`.
   122	    pub resolver: Arc<dyn Contributor>,
   123	}
   124	
   125	/// An enumerable declaration returned by [`ShellEnvironment::list`].
   126	#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
   127	#[serde(crate = "dsh_prelude::serde")]
   128	pub struct BashEnvVariableInfo {
   129	    /// Contributor that owns the variable.
   130	    pub contributor: String,
   131	    /// Declared `DSH_*` environment variable name.
   132	    pub key: String,
   133	    /// Concise description of the environment fact represented by the variable.
   134	    pub description: String,
   135	}
   136	
   137	/// Back-compatible concise name for [`BashEnvVariableInfo`].
   138	pub type Variable = BashEnvVariableInfo;
   139	
   140	#[derive(Default)]
   141	pub struct ExecutionFacts<'a> {
   142	    pub session_id: Option<&'a str>,
   143	    pub profile: Option<ProfileFacts<'a>>,
   144	    pub node_executable: Option<&'a Path>,
   145	}
   146	
   147	pub struct ProfileFacts<'a> {
   148	    pub name: &'a str,
   149	    pub directory: &'a Path,
   150	    pub install_anchor: &'a Path,
   151	}
   152	
   153	pub trait Contributor: Send + Sync {
   154	    fn resolve(&self, facts: &ExecutionFacts<'_>) -> BTreeMap<String, String>;
   155	}
   156	
   157	/// Every `ShellEnvError` code of the TypeScript oracle.
   158	#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
   159	pub enum ShellEnvErrorCode {
   160	    /// A contributor returned an undeclared key; the shell command must not run.
   161	    ContributionInvalid,
   162	}
   163	
   164	impl ShellEnvErrorCode {
   165	    /// Stable machine-routable code spelling.
   166	    pub fn as_str(self) -> &'static str {
   167	        match self {
   168	            Self::ContributionInvalid => "SHELL_ENV_CONTRIBUTION_INVALID",
   169	        }
   170	    }
   171	}
   172	
   173	/// Shell environment failure carrying a stable [`ShellEnvErrorCode`].
   174	#[derive(Debug, PartialEq, Eq)]
   175	pub struct ShellEnvError {
   176	    /// Stable machine-routable failure class.
   177	    pub code: ShellEnvErrorCode,
   178	    /// Error type name of the oracle, retained because consumers quote it.
   179	    pub name: &'static str,
   180	    /// Human-readable message naming the contributor and offending key.
   181	    pub message: String,
   182	}
   183	
   184	impl ShellEnvError {
   185	    /// Construct one coded shell-env failure.
   186	    pub fn new(message: impl Into<String>, code: ShellEnvErrorCode) -> Self {
   187	        Self {
   188	            code,
   189	            name: "ShellEnvError",
   190	            message: message.into(),
   191	        }
   192	    }
   193	}
   194	
   195	impl fmt::Display for ShellEnvError {
   196	    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
   197	        f.write_str(&self.message)
   198	    }
   199	}
   200	impl std::error::Error for ShellEnvError {}
   201	
   202	/// Ordinary registration failure. In TypeScript these validation failures are
   203	/// plain `Error`s; unlike resolver drift they deliberately carry no `code`.
   204	#[derive(Debug, PartialEq, Eq)]
   205	pub struct RegistrationError {
   206	    /// Validation failure message.
   207	    pub message: String,
   208	}
   209	
   210	impl RegistrationError {
   211	    fn new(message: impl Into<String>) -> Self {
   212	        Self {
   213	            message: message.into(),
   214	        }
   215	    }
   216	}
   217	
   218	impl fmt::Display for RegistrationError {
   219	    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
   220	        f.write_str(&self.message)
   221	    }
   222	}
   223	impl std::error::Error for RegistrationError {}
   224	
   225	struct Contribution {
   226	    variables: BTreeMap<String, String>,
   227	    resolver: Arc<dyn Contributor>,
   228	}
   229	type Contributions = Mutex<BTreeMap<String, Arc<Contribution>>>;
   230	
   231	pub struct Registration {
   232	    registry: Weak<Contributions>,
   233	    name: String,
   234	}
   235	impl Drop for Registration {
   236	    fn drop(&mut self) {
   237	        if let Some(registry) = self.registry.upgrade() {
   238	            registry
   239	                .lock()
   240	                .expect("shell environment registry")
   241	                .remove(&self.name);
   242	        }
   243	    }
   244	}
   245	
   246	pub struct ShellEnvironment {
   247	    home: PathBuf,
   248	    contributors: Arc<Contributions>,
   249	}
   250	
   251	impl ShellEnvironment {
   252	    pub fn new(home: PathBuf) -> Self {
   253	        Self {
   254	            home,
   255	            contributors: Arc::default(),
   256	        }
   257	    }
   258	
   259	    pub fn register(
   260	        &self,
