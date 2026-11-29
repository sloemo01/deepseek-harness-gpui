   445	    this.pumpFileUploads()
   446	  }
   447	
   448	  /** Start queued upload Workers until the configured concurrency is occupied. */
   449	  private pumpFileUploads(): void {
   450	    while (this.activeFileUploads < (this.maxConcurrentFileUploads.getSnapshot() ?? ABSENT_UPLOAD_LIMIT)) {
   451	      const task = this.fileUploadQueue.shift()
   452	      if (task === undefined) return
   453	      this.activeFileUploads += 1
   454	      void task.run().finally(() => {
   455	        this.activeFileUploads -= 1
   456	        task.settle()
   457	        this.pumpFileUploads()
   458	      })
   459	    }
   460	  }
