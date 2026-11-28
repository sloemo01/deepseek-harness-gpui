import { formatCacheHitPercent } from '/Users/devin/repos/deepseek-harness/packages/client/ui-chat/src/client/chat/token-format.ts'
import { formatTokensPerSecond, formatRunDuration } from '/Users/devin/repos/deepseek-harness/packages/client/ui-chat/src/client/chat/message-chrome.ts'
console.log(formatCacheHitPercent(2816,5861), formatTokensPerSecond(115/1.7), formatRunDuration(48000,(k:string)=>k).map(x=>x.text).join(''))
