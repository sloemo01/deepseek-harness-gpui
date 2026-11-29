import { createRoot } from 'react-dom/client'
import 'oracle/ui-theme/src/styles/base.css'
import 'oracle/ui-theme/src/styles/design-platform.css'
import 'oracle/ui-theme/src/styles/focus.css'
import { DirectoryBrowser } from 'db'
import './harness.css'

const mode = new URLSearchParams(location.search).get('mode') || 'loading'
const copy = {
  'browser.title': 'Select Workspace Directory',
  'browser.home': 'Home',
  'browser.loading': 'Loading…',
  'browser.truncated': 'Too many folders to list; only the beginning is shown.',
  'browser.editPath': 'Edit path',
  'browser.newFolder': 'New folder',
  'browser.createIn': 'Create in {name}',
  'browser.showHidden': 'Show hidden files',
  'browser.cancel': 'Cancel',
  'browser.open': 'Open',
  'browser.create': 'Create',
}
const t = key => copy[key] ?? key
const entry = name => ({ name, path: `/Users/devin/${name}`, hidden: name.startsWith('.') })
const listing = {
  path: '/Users/devin', home: '/Users/devin', truncated: mode === 'truncated',
  crumbs: [{ name: '/', path: '/', hidden: false }, { name: 'Users', path: '/Users', hidden: false }, { name: 'devin', path: '/Users/devin', hidden: false }],
  entries: [entry('alpha'), entry('beta'), entry('.hidden')],
}
function listDirectory() {
  if (window.__SCAN_START === undefined) window.__SCAN_START = performance.now()
  if (mode === 'loading') return new Promise(() => {})
  if (mode === 'error') return Promise.reject(new Error('Permission denied'))
  return Promise.resolve(listing)
}
window.__ORACLE_MODE__ = mode
createRoot(document.getElementById('root')).render(
  <DirectoryBrowser open listDirectory={listDirectory} createDirectory={() => Promise.resolve('/x')} onOpen={() => {}} onClose={() => {}} busy={false} t={t} />,
)
