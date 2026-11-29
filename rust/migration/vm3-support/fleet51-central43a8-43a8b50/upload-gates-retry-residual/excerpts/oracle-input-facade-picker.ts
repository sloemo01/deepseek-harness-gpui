738:   bindFilePicker(picker: Parameters<ComposerKeyboard['bindFilePicker']>[0]): () => void {
739:     this.filePicker = picker
740:     return () => {
741:       if (this.filePicker === picker) this.filePicker = undefined
742:     }
743:   }
744: 
745:   /**
746:    * Read the mounted composer's live file-intake availability.
747:    * @returns false when no accepting composer is mounted.
748:    */
749:   canPickFiles(): boolean {
750:     return this.filePicker?.available() === true
751:   }
752: 
753:   /**
754:    * Open the native file dialog when the mounted composer accepts files.
755:    * @returns whether the opener was called.
756:    */
757:   pickFiles(): boolean {
758:     if (this.filePicker === undefined || !this.filePicker.available()) return false
759:     this.filePicker.open()
760:     return true
...
