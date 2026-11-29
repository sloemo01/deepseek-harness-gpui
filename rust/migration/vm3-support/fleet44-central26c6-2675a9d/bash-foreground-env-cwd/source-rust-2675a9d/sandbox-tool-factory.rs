  2236	struct ShellToolFactory {
  2237	    kind: ShellToolKind,
  2238	    required: [String; 5],
  2239	}
  2240	
  2241	impl NativeFactory for ShellToolFactory {
  2242	    fn required_services(&self) -> &[String] {
  2243	        &self.required
  2244	    }
  2245	
  2246	    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
  2247	        Ok(Arc::new(ShellToolPlugin {
  2248	            kind: self.kind,
  2249	            config: parse_shell_tool_config(config)?,
  2250	        }))
  2251	    }
  2252	}
