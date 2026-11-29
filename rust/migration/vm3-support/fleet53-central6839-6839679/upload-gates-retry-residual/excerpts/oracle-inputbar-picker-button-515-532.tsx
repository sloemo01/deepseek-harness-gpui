   515	                disabled={locked || toggleCommandMenu === undefined}
   516	                onMouseDown={keepFocus}
   517	                onClick={onToggleCommandMenu}
   518	              >
   519	                <IconPlusOutlineMedium size={14} />
   520	              </button>
   521	            </Tooltip>
   522	            <input
   523	              ref={fileInputRef}
   524	              type="file"
   525	              multiple
   526	              disabled={!canAcceptDrop || subagent !== null}
   527	              hidden
   528	              onChange={onPickFiles}
   529	            />
   530	            <div className={css.modes}>
   531	              {sessionId === undefined ? null : renderSlot('conversation.input.permission', { locked })}
   532	              {sessionId === undefined ? null : renderSlot('conversation.input.plan', { locked })}
