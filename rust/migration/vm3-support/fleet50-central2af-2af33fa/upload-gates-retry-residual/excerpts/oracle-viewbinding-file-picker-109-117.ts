   109	export function installDraftFilePicker(
   110	  keyboard: ComposerKeyboard,
   111	  gate: MutableRefObject<Pick<DraftViewGate, 'canAcceptDrop'>>,
   112	  fileInputRef: RefObject<HTMLInputElement>,
   113	): () => void {
   114	  return keyboard.bindFilePicker({
   115	    available: () => gate.current.canAcceptDrop && fileInputRef.current !== null && !fileInputRef.current.disabled,
   116	    open: () => { fileInputRef.current?.click() },
   117	  })
