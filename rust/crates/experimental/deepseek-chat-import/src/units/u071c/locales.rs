//! Exact `deepseekChatImport` locale dictionaries and formatting helpers.

/// Dictionary namespace owned by this plugin.
pub const NS: &str = "deepseekChatImport";

/// One complete dictionary row: language, key, message.
pub const MESSAGES: &[(&str, &str, &str)] = &[
    ("zh", "settings.title", "导入 DeepSeek 会话"),
    ("zh", "settings.description", "从 DeepSeek 账号或官网导出的 ZIP 文件导入聊天记录，在 DeepSeek Harness 中继续对话"),
    ("zh", "settings.action", "导入"),
    ("zh", "dialog.title", "导入 DeepSeek 会话"),
    ("zh", "dialog.drop", "将 ZIP 文件拖到此处，或点击选择"),
    ("zh", "dialog.dropActive", "松开以选择此文件"),
    ("zh", "dialog.dropHint", "DeepSeek 官网导出的 deepseek_data-*.zip"),
    ("zh", "dialog.source", "导入方式"),
    ("zh", "dialog.sourceAccount", "从账号导入"),
    ("zh", "dialog.sourceFile", "上传 ZIP 文件"),
    ("zh", "dialog.accountFallback", "DeepSeek 账号"),
    ("zh", "dialog.accountSignedOut", "登录 DeepSeek 账号后，可以直接导入聊天记录。"),
    ("zh", "dialog.signIn", "登录"),
    ("zh", "dialog.file", "导出文件"),
    ("zh", "dialog.changeFile", "重新选择"),
    ("zh", "dialog.workspace", "导入到"),
    ("zh", "dialog.chooseWorkspace", "选择工作区"),
    ("zh", "dialog.oneTimeNote", "导入是一次性的，之后在 DeepSeek 官网的对话不会自动同步。"),
    ("zh", "dialog.limitNote", "每次最多导入最近更新的 {count} 个对话，再次导入可能重复。"),
    ("zh", "dialog.cancel", "取消"),
    ("zh", "dialog.close", "关闭"),
    ("zh", "dialog.import", "导入"),
    ("zh", "dialog.importing", "正在导入…"),
    ("zh", "dialog.importingCount", "正在导入 {done}/{total}"),
    ("zh", "dialog.uploading", "正在上传 {percent}%"),
    ("zh", "dialog.requestingExport", "正在请求导出聊天记录…"),
    ("zh", "dialog.waitingExport", "DeepSeek 正在导出聊天记录…"),
    ("zh", "dialog.waitingExportHint", "聊天记录较多时需要几分钟。关闭后导出仍会继续，再次点“导入”会接着进行。"),
    ("zh", "dialog.downloading", "正在下载 {percent}%"),
    ("zh", "dialog.downloadingSize", "正在下载，已下载 {size}"),
    ("zh", "dialog.done", "完成"),
    ("zh", "result.imported.one", "已导入 {count} 个会话到“{name}”。"),
    ("zh", "result.imported.other", "已导入 {count} 个会话到“{name}”。"),
    ("zh", "result.omitted.one", "{count} 个较早的会话超出导入上限，未导入。"),
    ("zh", "result.omitted.other", "{count} 个较早的会话超出导入上限，未导入。"),
    ("zh", "result.skipped.one", "{count} 个会话无法导入。"),
    ("zh", "result.skipped.other", "{count} 个会话无法导入。"),
    ("zh", "result.reusedExport", "这份导出生成于 {time}，之后的新对话不在其中。"),
    ("zh", "error.missing-manifest", "这不是 DeepSeek 导出数据：缺少 manifest.json。"),
    ("zh", "error.missing-index", "这不是 DeepSeek 导出数据：缺少 chat_session_index.json，或该文件无法读取。"),
    ("zh", "error.unsupported-version", "不支持该导出格式版本。"),
    ("zh", "error.unreadable-archive", "该文件不是可读取的 ZIP 压缩包"),
    ("zh", "error.no-conversations", "导出数据中没有可导入的会话。"),
    ("zh", "error.too-large", "文件过大：最多 {limit}。"),
    ("zh", "error.workspace-not-found", "所选工作区已不存在，请重新选择。"),
    ("zh", "error.busy", "已有一个导入正在进行，请稍后再试。"),
    ("zh", "error.signed-out", "登录已过期，请重新登录。"),
    ("zh", "error.no-chat-account", "当前登录的 DeepSeek 账号没有聊天记录。"),
    ("zh", "error.account-request-failed", "无法连接 DeepSeek，请稍后重试。"),
    ("zh", "error.export-failed", "DeepSeek 导出聊天记录失败，请稍后重试。"),
    ("zh", "error.export-timeout", "导出还没有完成。稍后再点“导入”，会接着等待这次导出。"),
    ("zh", "error.download-failed", "下载导出文件失败，请重试。"),
    ("zh", "error.staging-failed", "无法保存导出文件，请检查磁盘空间后重试。"),
    ("zh", "error.upload-failed", "上传失败：{message}"),
    ("zh", "error.request-failed", "导入请求失败：{message}"),
    ("zh", "error.unknown", "导入失败：{message}"),
    ("en", "settings.title", "Import DeepSeek chats"),
    ("en", "settings.description", "Import your chats from your DeepSeek account or from a ZIP export of the DeepSeek website, and continue them in DeepSeek Harness."),
    ("en", "settings.action", "Import"),
    ("en", "dialog.title", "Import DeepSeek chats"),
    ("en", "dialog.drop", "Drop a ZIP file here, or click to choose"),
    ("en", "dialog.dropActive", "Release to choose this file"),
    ("en", "dialog.dropHint", "deepseek_data-*.zip, exported from the DeepSeek website"),
    ("en", "dialog.source", "Import from"),
    ("en", "dialog.sourceAccount", "From account"),
    ("en", "dialog.sourceFile", "Upload ZIP file"),
    ("en", "dialog.accountFallback", "DeepSeek account"),
    ("en", "dialog.accountSignedOut", "Sign in to DeepSeek to import your chats directly."),
    ("en", "dialog.signIn", "Sign in"),
    ("en", "dialog.file", "Export file"),
    ("en", "dialog.changeFile", "Change"),
    ("en", "dialog.workspace", "Import into"),
    ("en", "dialog.chooseWorkspace", "Choose workspace"),
    ("en", "dialog.oneTimeNote", "The import runs once. Later chats on the DeepSeek website are not synced automatically."),
    ("en", "dialog.limitNote", "Each import takes the most recently updated conversations, up to a limit of {count}. Importing again can create duplicate sessions."),
    ("en", "dialog.cancel", "Cancel"),
    ("en", "dialog.close", "Close"),
    ("en", "dialog.import", "Import"),
    ("en", "dialog.importing", "Importing…"),
    ("en", "dialog.importingCount", "Importing {done}/{total}"),
    ("en", "dialog.uploading", "Uploading {percent}%"),
    ("en", "dialog.requestingExport", "Requesting your chat export…"),
    ("en", "dialog.waitingExport", "DeepSeek is exporting your chats…"),
    ("en", "dialog.waitingExportHint", "A long history can take a few minutes. The export continues after you close this dialog; click Import again to pick it up."),
    ("en", "dialog.downloading", "Downloading {percent}%"),
    ("en", "dialog.downloadingSize", "Downloading, {size} received"),
    ("en", "dialog.done", "Done"),
    ("en", "result.imported.one", "Imported {count} session into {name}."),
    ("en", "result.imported.other", "Imported {count} sessions into {name}."),
    ("en", "result.omitted.one", "{count} older conversation exceeded the import limit and was not imported."),
    ("en", "result.omitted.other", "{count} older conversations exceeded the import limit and were not imported."),
    ("en", "result.skipped.one", "{count} conversation could not be imported."),
    ("en", "result.skipped.other", "{count} conversations could not be imported."),
    ("en", "result.reusedExport", "This export was created on {time}. Later chats are not included."),
    ("en", "error.missing-manifest", "This is not a DeepSeek export: manifest.json is missing."),
    ("en", "error.missing-index", "This is not a DeepSeek export: chat_session_index.json is missing or unreadable."),
    ("en", "error.unsupported-version", "This export format version is not supported."),
    ("en", "error.unreadable-archive", "The file is not a readable ZIP archive."),
    ("en", "error.no-conversations", "The export contains no conversations that can be imported."),
    ("en", "error.too-large", "The file is too large: the limit is {limit}."),
    ("en", "error.workspace-not-found", "The chosen workspace no longer exists. Choose another one."),
    ("en", "error.busy", "Another import is running. Try again later."),
    ("en", "error.signed-out", "Your DeepSeek sign-in has expired. Sign in again."),
    ("en", "error.no-chat-account", "The signed-in DeepSeek account has no chat history."),
    ("en", "error.account-request-failed", "Could not reach DeepSeek. Try again later."),
    ("en", "error.export-failed", "DeepSeek could not export your chats. Try again later."),
    ("en", "error.export-timeout", "The export is not finished yet. Click Import again later to keep waiting for it."),
    ("en", "error.download-failed", "Could not download the export. Try again."),
    ("en", "error.staging-failed", "Could not save the export to disk. Check the free disk space and try again."),
    ("en", "error.upload-failed", "Upload failed: {message}"),
    ("en", "error.request-failed", "The import request failed: {message}"),
    ("en", "error.unknown", "Import failed: {message}"),
    ("ja", "settings.title", "DeepSeek のチャットをインポート"),
    ("ja", "settings.description", "DeepSeek アカウント、または DeepSeek の Web サイトからエクスポートした ZIP ファイルからチャット履歴をインポートし、DeepSeek Harness で続けられます。"),
    ("ja", "settings.action", "インポート"),
    ("ja", "dialog.title", "DeepSeek のチャットをインポート"),
    ("ja", "dialog.drop", "ZIP ファイルをここにドロップするか、クリックして選択"),
    ("ja", "dialog.dropActive", "ドロップしてこのファイルを選択"),
    ("ja", "dialog.dropHint", "DeepSeek の Web サイトからエクスポートした deepseek_data-*.zip"),
    ("ja", "dialog.source", "インポート方法"),
    ("ja", "dialog.sourceAccount", "アカウントから"),
    ("ja", "dialog.sourceFile", "ZIP ファイルをアップロード"),
    ("ja", "dialog.accountFallback", "DeepSeek アカウント"),
    ("ja", "dialog.accountSignedOut", "DeepSeek にログインすると、チャット履歴を直接インポートできます。"),
    ("ja", "dialog.signIn", "ログイン"),
    ("ja", "dialog.file", "エクスポートファイル"),
    ("ja", "dialog.changeFile", "変更"),
    ("ja", "dialog.workspace", "インポート先"),
    ("ja", "dialog.chooseWorkspace", "ワークスペースを選択"),
    ("ja", "dialog.oneTimeNote", "インポートは 1 回限りです。その後の DeepSeek Web サイトでのチャットは自動的に同期されません。"),
    ("ja", "dialog.limitNote", "インポートするのは最近更新された会話で、上限は {count} 件です。再度インポートするとセッションが重複する可能性があります。"),
    ("ja", "dialog.cancel", "キャンセル"),
    ("ja", "dialog.close", "閉じる"),
    ("ja", "dialog.import", "インポート"),
    ("ja", "dialog.importing", "インポート中…"),
    ("ja", "dialog.importingCount", "インポート中 {done}/{total}"),
    ("ja", "dialog.uploading", "アップロード中 {percent}%"),
    ("ja", "dialog.requestingExport", "チャット履歴のエクスポートをリクエスト中…"),
    ("ja", "dialog.waitingExport", "DeepSeek がチャット履歴をエクスポート中…"),
    ("ja", "dialog.waitingExportHint", "履歴が多い場合は数分かかります。このダイアログを閉じてもエクスポートは続行され、もう一度「インポート」をクリックすると再開できます。"),
    ("ja", "dialog.downloading", "ダウンロード中 {percent}%"),
    ("ja", "dialog.downloadingSize", "ダウンロード中（{size} 受信済み）"),
    ("ja", "dialog.done", "完了"),
    ("ja", "result.imported.one", "{count} 件のセッションを「{name}」にインポートしました。"),
    ("ja", "result.imported.other", "{count} 件のセッションを「{name}」にインポートしました。"),
    ("ja", "result.omitted.one", "古い {count} 件の会話はインポート上限を超えたため、インポートされませんでした。"),
    ("ja", "result.omitted.other", "古い {count} 件の会話はインポート上限を超えたため、インポートされませんでした。"),
    ("ja", "result.skipped.one", "{count} 件の会話をインポートできませんでした。"),
    ("ja", "result.skipped.other", "{count} 件の会話をインポートできませんでした。"),
    ("ja", "result.reusedExport", "このエクスポートは {time} に作成されました。それ以降の会話は含まれません。"),
    ("ja", "error.missing-manifest", "DeepSeek のエクスポートではありません: manifest.json がありません。"),
    ("ja", "error.missing-index", "DeepSeek のエクスポートではありません: chat_session_index.json がないか、読み取れません。"),
    ("ja", "error.unsupported-version", "このエクスポート形式のバージョンには対応していません。"),
    ("ja", "error.unreadable-archive", "このファイルは読み取り可能な ZIP アーカイブではありません。"),
    ("ja", "error.no-conversations", "エクスポートにインポートできる会話がありません。"),
    ("ja", "error.too-large", "ファイルが大きすぎます。上限は {limit} です。"),
    ("ja", "error.workspace-not-found", "選択したワークスペースはもう存在しません。別のワークスペースを選択してください。"),
    ("ja", "error.busy", "別のインポートが実行中です。しばらくしてからやり直してください。"),
    ("ja", "error.signed-out", "DeepSeek のログインの有効期限が切れました。もう一度ログインしてください。"),
    ("ja", "error.no-chat-account", "ログイン中の DeepSeek アカウントにはチャット履歴がありません。"),
    ("ja", "error.account-request-failed", "DeepSeek に接続できませんでした。しばらくしてからやり直してください。"),
    ("ja", "error.export-failed", "DeepSeek がチャット履歴をエクスポートできませんでした。しばらくしてからやり直してください。"),
    ("ja", "error.export-timeout", "エクスポートがまだ完了していません。あとでもう一度「インポート」をクリックすると、このエクスポートの完了を引き続き待ちます。"),
    ("ja", "error.download-failed", "エクスポートをダウンロードできませんでした。やり直してください。"),
    ("ja", "error.staging-failed", "エクスポートをディスクに保存できませんでした。空き容量を確認して、やり直してください。"),
    ("ja", "error.upload-failed", "アップロードに失敗しました: {message}"),
    ("ja", "error.request-failed", "インポートのリクエストに失敗しました: {message}"),
    ("ja", "error.unknown", "インポートに失敗しました: {message}"),
    ("es", "settings.title", "Importar chats de DeepSeek"),
    ("es", "settings.description", "Importa tus chats desde tu cuenta de DeepSeek o desde un ZIP exportado del sitio web de DeepSeek y continúalos en DeepSeek Harness."),
    ("es", "settings.action", "Importar"),
    ("es", "dialog.title", "Importar chats de DeepSeek"),
    ("es", "dialog.drop", "Suelta aquí un archivo ZIP o haz clic para elegirlo"),
    ("es", "dialog.dropActive", "Suelta para elegir este archivo"),
    ("es", "dialog.dropHint", "deepseek_data-*.zip, exportado desde el sitio web de DeepSeek"),
    ("es", "dialog.source", "Importar desde"),
    ("es", "dialog.sourceAccount", "Desde la cuenta"),
    ("es", "dialog.sourceFile", "Subir archivo ZIP"),
    ("es", "dialog.accountFallback", "Cuenta de DeepSeek"),
    ("es", "dialog.accountSignedOut", "Inicia sesión en DeepSeek para importar tus chats directamente."),
    ("es", "dialog.signIn", "Iniciar sesión"),
    ("es", "dialog.file", "Archivo exportado"),
    ("es", "dialog.changeFile", "Cambiar"),
    ("es", "dialog.workspace", "Importar a"),
    ("es", "dialog.chooseWorkspace", "Elegir espacio de trabajo"),
    ("es", "dialog.oneTimeNote", "La importación se realiza una sola vez. Los chats posteriores en el sitio web de DeepSeek no se sincronizan automáticamente."),
    ("es", "dialog.limitNote", "Cada importación trae las conversaciones actualizadas más recientemente, con un límite de {count}. Volver a importar puede crear sesiones duplicadas."),
    ("es", "dialog.cancel", "Cancelar"),
    ("es", "dialog.close", "Cerrar"),
    ("es", "dialog.import", "Importar"),
    ("es", "dialog.importing", "Importando…"),
    ("es", "dialog.importingCount", "Importando {done}/{total}"),
    ("es", "dialog.uploading", "Subiendo {percent}%"),
    ("es", "dialog.requestingExport", "Solicitando la exportación de tus chats…"),
    ("es", "dialog.waitingExport", "DeepSeek está exportando tus chats…"),
    ("es", "dialog.waitingExportHint", "Un historial largo puede tardar unos minutos. La exportación continúa si cierras este diálogo; vuelve a hacer clic en Importar para retomarla."),
    ("es", "dialog.downloading", "Descargando {percent}%"),
    ("es", "dialog.downloadingSize", "Descargando, {size} recibidos"),
    ("es", "dialog.done", "Listo"),
    ("es", "result.imported.one", "Se importó {count} sesión en {name}."),
    ("es", "result.imported.other", "Se importaron {count} sesiones en {name}."),
    ("es", "result.omitted.one", "{count} conversación más antigua superó el límite de importación y no se importó."),
    ("es", "result.omitted.other", "{count} conversaciones más antiguas superaron el límite de importación y no se importaron."),
    ("es", "result.skipped.one", "No se pudo importar {count} conversación."),
    ("es", "result.skipped.other", "No se pudieron importar {count} conversaciones."),
    ("es", "result.reusedExport", "Esta exportación se creó el {time}. Los chats posteriores no están incluidos."),
    ("es", "error.missing-manifest", "No es una exportación de DeepSeek: falta manifest.json."),
    ("es", "error.missing-index", "No es una exportación de DeepSeek: falta chat_session_index.json o no se puede leer."),
    ("es", "error.unsupported-version", "Esta versión del formato de exportación no es compatible."),
    ("es", "error.unreadable-archive", "El archivo no es un ZIP legible."),
    ("es", "error.no-conversations", "La exportación no contiene conversaciones que se puedan importar."),
    ("es", "error.too-large", "El archivo es demasiado grande: el límite es {limit}."),
    ("es", "error.workspace-not-found", "El espacio de trabajo elegido ya no existe. Elige otro."),
    ("es", "error.busy", "Ya hay una importación en curso. Inténtalo más tarde."),
    ("es", "error.signed-out", "Tu sesión de DeepSeek ha caducado. Vuelve a iniciar sesión."),
    ("es", "error.no-chat-account", "La cuenta de DeepSeek con la que has iniciado sesión no tiene historial de chats."),
    ("es", "error.account-request-failed", "No se pudo conectar con DeepSeek. Inténtalo más tarde."),
    ("es", "error.export-failed", "DeepSeek no pudo exportar tus chats. Inténtalo más tarde."),
    ("es", "error.export-timeout", "La exportación aún no ha terminado. Vuelve a hacer clic en Importar más tarde para seguir esperándola."),
    ("es", "error.download-failed", "No se pudo descargar la exportación. Inténtalo de nuevo."),
    ("es", "error.staging-failed", "No se pudo guardar la exportación en el disco. Comprueba el espacio libre e inténtalo de nuevo."),
    ("es", "error.upload-failed", "Error al subir: {message}"),
    ("es", "error.request-failed", "Error en la solicitud de importación: {message}"),
    ("es", "error.unknown", "Error al importar: {message}"),
    ("fr", "settings.title", "Importer des discussions DeepSeek"),
    ("fr", "settings.description", "Importez vos discussions depuis votre compte DeepSeek ou depuis un ZIP exporté du site DeepSeek, puis poursuivez-les dans DeepSeek Harness."),
    ("fr", "settings.action", "Importer"),
    ("fr", "dialog.title", "Importer des discussions DeepSeek"),
    ("fr", "dialog.drop", "Déposez un fichier ZIP ici ou cliquez pour le choisir"),
    ("fr", "dialog.dropActive", "Relâchez pour choisir ce fichier"),
    ("fr", "dialog.dropHint", "deepseek_data-*.zip, exporté depuis le site DeepSeek"),
    ("fr", "dialog.source", "Importer depuis"),
    ("fr", "dialog.sourceAccount", "Depuis le compte"),
    ("fr", "dialog.sourceFile", "Téléverser un fichier ZIP"),
    ("fr", "dialog.accountFallback", "Compte DeepSeek"),
    ("fr", "dialog.accountSignedOut", "Connectez-vous à DeepSeek pour importer directement vos discussions."),
    ("fr", "dialog.signIn", "Se connecter"),
    ("fr", "dialog.file", "Fichier exporté"),
    ("fr", "dialog.changeFile", "Changer"),
    ("fr", "dialog.workspace", "Importer dans"),
    ("fr", "dialog.chooseWorkspace", "Choisir un espace de travail"),
    ("fr", "dialog.oneTimeNote", "L’importation est ponctuelle. Les discussions ultérieures sur le site DeepSeek ne sont pas synchronisées automatiquement."),
    ("fr", "dialog.limitNote", "Chaque importation reprend les conversations mises à jour le plus récemment, dans la limite de {count}. Importer à nouveau peut créer des sessions en double."),
    ("fr", "dialog.cancel", "Annuler"),
    ("fr", "dialog.close", "Fermer"),
    ("fr", "dialog.import", "Importer"),
    ("fr", "dialog.importing", "Importation…"),
    ("fr", "dialog.importingCount", "Importation {done}/{total}"),
    ("fr", "dialog.uploading", "Envoi {percent} %"),
    ("fr", "dialog.requestingExport", "Demande d’exportation de vos discussions…"),
    ("fr", "dialog.waitingExport", "DeepSeek exporte vos discussions…"),
    ("fr", "dialog.waitingExportHint", "Un long historique peut prendre quelques minutes. L’exportation se poursuit si vous fermez cette fenêtre ; cliquez de nouveau sur Importer pour la reprendre."),
    ("fr", "dialog.downloading", "Téléchargement {percent} %"),
    ("fr", "dialog.downloadingSize", "Téléchargement, {size} reçus"),
    ("fr", "dialog.done", "Terminé"),
    ("fr", "result.imported.one", "{count} session importée dans {name}."),
    ("fr", "result.imported.other", "{count} sessions importées dans {name}."),
    ("fr", "result.omitted.one", "{count} conversation plus ancienne dépassait la limite d’importation et n’a pas été importée."),
    ("fr", "result.omitted.other", "{count} conversations plus anciennes dépassaient la limite d’importation et n’ont pas été importées."),
    ("fr", "result.skipped.one", "{count} conversation n’a pas pu être importée."),
    ("fr", "result.skipped.other", "{count} conversations n’ont pas pu être importées."),
    ("fr", "result.reusedExport", "Cette exportation a été créée le {time}. Les discussions ultérieures n’y figurent pas."),
    ("fr", "error.missing-manifest", "Ce n’est pas un export DeepSeek : manifest.json est absent."),
    ("fr", "error.missing-index", "Ce n’est pas un export DeepSeek : chat_session_index.json est absent ou illisible."),
    ("fr", "error.unsupported-version", "Cette version du format d’export n’est pas prise en charge."),
    ("fr", "error.unreadable-archive", "Le fichier n’est pas une archive ZIP lisible."),
    ("fr", "error.no-conversations", "L’export ne contient aucune conversation importable."),
    ("fr", "error.too-large", "Le fichier est trop volumineux : la limite est de {limit}."),
    ("fr", "error.workspace-not-found", "L’espace de travail choisi n’existe plus. Choisissez-en un autre."),
    ("fr", "error.busy", "Une autre importation est en cours. Réessayez plus tard."),
    ("fr", "error.signed-out", "Votre connexion à DeepSeek a expiré. Reconnectez-vous."),
    ("fr", "error.no-chat-account", "Le compte DeepSeek connecté n’a aucun historique de discussions."),
    ("fr", "error.account-request-failed", "Impossible de joindre DeepSeek. Réessayez plus tard."),
    ("fr", "error.export-failed", "DeepSeek n’a pas pu exporter vos discussions. Réessayez plus tard."),
    ("fr", "error.export-timeout", "L’exportation n’est pas encore terminée. Cliquez de nouveau sur Importer plus tard pour continuer à l’attendre."),
    ("fr", "error.download-failed", "Impossible de télécharger l’exportation. Réessayez."),
    ("fr", "error.staging-failed", "Impossible d’enregistrer l’exportation sur le disque. Vérifiez l’espace libre et réessayez."),
    ("fr", "error.upload-failed", "Échec de l’envoi : {message}"),
    ("fr", "error.request-failed", "Échec de la demande d’importation : {message}"),
    ("fr", "error.unknown", "Échec de l’importation : {message}"),
    ("de", "settings.title", "DeepSeek-Chats importieren"),
    ("de", "settings.description", "Importiere deine Chats aus deinem DeepSeek-Konto oder aus einem ZIP-Export der DeepSeek-Website und setze sie in DeepSeek Harness fort."),
    ("de", "settings.action", "Importieren"),
    ("de", "dialog.title", "DeepSeek-Chats importieren"),
    ("de", "dialog.drop", "ZIP-Datei hier ablegen oder klicken, um sie auszuwählen"),
    ("de", "dialog.dropActive", "Loslassen, um diese Datei auszuwählen"),
    ("de", "dialog.dropHint", "deepseek_data-*.zip, von der DeepSeek-Website exportiert"),
    ("de", "dialog.source", "Importieren aus"),
    ("de", "dialog.sourceAccount", "Aus dem Konto"),
    ("de", "dialog.sourceFile", "ZIP-Datei hochladen"),
    ("de", "dialog.accountFallback", "DeepSeek-Konto"),
    ("de", "dialog.accountSignedOut", "Melde dich bei DeepSeek an, um deine Chats direkt zu importieren."),
    ("de", "dialog.signIn", "Anmelden"),
    ("de", "dialog.file", "Exportdatei"),
    ("de", "dialog.changeFile", "Ändern"),
    ("de", "dialog.workspace", "Importieren in"),
    ("de", "dialog.chooseWorkspace", "Arbeitsbereich auswählen"),
    ("de", "dialog.oneTimeNote", "Der Import erfolgt einmalig. Spätere Chats auf der DeepSeek-Website werden nicht automatisch synchronisiert."),
    ("de", "dialog.limitNote", "Jeder Import übernimmt die zuletzt aktualisierten Unterhaltungen, höchstens {count}. Ein erneuter Import kann doppelte Sitzungen erzeugen."),
    ("de", "dialog.cancel", "Abbrechen"),
    ("de", "dialog.close", "Schließen"),
    ("de", "dialog.import", "Importieren"),
    ("de", "dialog.importing", "Wird importiert…"),
    ("de", "dialog.importingCount", "Wird importiert {done}/{total}"),
    ("de", "dialog.uploading", "Wird hochgeladen {percent} %"),
    ("de", "dialog.requestingExport", "Export deiner Chats wird angefordert…"),
    ("de", "dialog.waitingExport", "DeepSeek exportiert deine Chats…"),
    ("de", "dialog.waitingExportHint", "Ein langer Verlauf kann einige Minuten dauern. Der Export läuft weiter, wenn du diesen Dialog schließt; klicke erneut auf Importieren, um ihn fortzusetzen."),
    ("de", "dialog.downloading", "Wird heruntergeladen {percent} %"),
    ("de", "dialog.downloadingSize", "Wird heruntergeladen, {size} empfangen"),
    ("de", "dialog.done", "Fertig"),
    ("de", "result.imported.one", "{count} Sitzung in {name} importiert."),
    ("de", "result.imported.other", "{count} Sitzungen in {name} importiert."),
    ("de", "result.omitted.one", "{count} ältere Unterhaltung überschritt das Importlimit und wurde nicht importiert."),
    ("de", "result.omitted.other", "{count} ältere Unterhaltungen überschritten das Importlimit und wurden nicht importiert."),
    ("de", "result.skipped.one", "{count} Unterhaltung konnte nicht importiert werden."),
    ("de", "result.skipped.other", "{count} Unterhaltungen konnten nicht importiert werden."),
    ("de", "result.reusedExport", "Dieser Export wurde am {time} erstellt. Spätere Chats sind nicht enthalten."),
    ("de", "error.missing-manifest", "Das ist kein DeepSeek-Export: manifest.json fehlt."),
    ("de", "error.missing-index", "Das ist kein DeepSeek-Export: chat_session_index.json fehlt oder ist unlesbar."),
    ("de", "error.unsupported-version", "Diese Version des Exportformats wird nicht unterstützt."),
    ("de", "error.unreadable-archive", "Die Datei ist kein lesbares ZIP-Archiv."),
    ("de", "error.no-conversations", "Der Export enthält keine importierbaren Unterhaltungen."),
    ("de", "error.too-large", "Die Datei ist zu groß: Das Limit beträgt {limit}."),
    ("de", "error.workspace-not-found", "Der gewählte Arbeitsbereich existiert nicht mehr. Wähle einen anderen."),
    ("de", "error.busy", "Ein anderer Import läuft bereits. Versuche es später erneut."),
    ("de", "error.signed-out", "Deine DeepSeek-Anmeldung ist abgelaufen. Melde dich erneut an."),
    ("de", "error.no-chat-account", "Das angemeldete DeepSeek-Konto hat keinen Chatverlauf."),
    ("de", "error.account-request-failed", "DeepSeek ist nicht erreichbar. Versuche es später erneut."),
    ("de", "error.export-failed", "DeepSeek konnte deine Chats nicht exportieren. Versuche es später erneut."),
    ("de", "error.export-timeout", "Der Export ist noch nicht abgeschlossen. Klicke später erneut auf Importieren, um weiter darauf zu warten."),
    ("de", "error.download-failed", "Der Export konnte nicht heruntergeladen werden. Versuche es erneut."),
    ("de", "error.staging-failed", "Der Export konnte nicht auf dem Datenträger gespeichert werden. Prüfe den freien Speicherplatz und versuche es erneut."),
    ("de", "error.upload-failed", "Hochladen fehlgeschlagen: {message}"),
    ("de", "error.request-failed", "Importanfrage fehlgeschlagen: {message}"),
    ("de", "error.unknown", "Import fehlgeschlagen: {message}"),
    ("ru", "settings.title", "Импортировать чаты DeepSeek"),
    ("ru", "settings.description", "Импортируйте чаты из аккаунта DeepSeek или из ZIP-экспорта с сайта DeepSeek и продолжайте их в DeepSeek Harness."),
    ("ru", "settings.action", "Импортировать"),
    ("ru", "dialog.title", "Импорт чатов DeepSeek"),
    ("ru", "dialog.drop", "Перетащите ZIP-файл сюда или нажмите, чтобы выбрать"),
    ("ru", "dialog.dropActive", "Отпустите, чтобы выбрать этот файл"),
    ("ru", "dialog.dropHint", "deepseek_data-*.zip, экспортированный с сайта DeepSeek"),
    ("ru", "dialog.source", "Источник импорта"),
    ("ru", "dialog.sourceAccount", "Из аккаунта"),
    ("ru", "dialog.sourceFile", "Загрузить ZIP-файл"),
    ("ru", "dialog.accountFallback", "Аккаунт DeepSeek"),
    ("ru", "dialog.accountSignedOut", "Войдите в DeepSeek, чтобы импортировать чаты напрямую."),
    ("ru", "dialog.signIn", "Войти"),
    ("ru", "dialog.file", "Файл экспорта"),
    ("ru", "dialog.changeFile", "Изменить"),
    ("ru", "dialog.workspace", "Импортировать в"),
    ("ru", "dialog.chooseWorkspace", "Выбрать рабочее пространство"),
    ("ru", "dialog.oneTimeNote", "Импорт выполняется один раз. Последующие чаты на сайте DeepSeek не синхронизируются автоматически."),
    ("ru", "dialog.limitNote", "Каждый импорт переносит недавно обновлённые беседы, но не более {count}. Повторный импорт может создать дубликаты сеансов."),
    ("ru", "dialog.cancel", "Отмена"),
    ("ru", "dialog.close", "Закрыть"),
    ("ru", "dialog.import", "Импортировать"),
    ("ru", "dialog.importing", "Импорт…"),
    ("ru", "dialog.importingCount", "Импорт {done}/{total}"),
    ("ru", "dialog.uploading", "Загрузка {percent}%"),
    ("ru", "dialog.requestingExport", "Запрос экспорта чатов…"),
    ("ru", "dialog.waitingExport", "DeepSeek экспортирует ваши чаты…"),
    ("ru", "dialog.waitingExportHint", "Большая история может занять несколько минут. Экспорт продолжится, если закрыть это окно; нажмите «Импорт» ещё раз, чтобы вернуться к нему."),
    ("ru", "dialog.downloading", "Скачивание {percent}%"),
    ("ru", "dialog.downloadingSize", "Скачивание, получено {size}"),
    ("ru", "dialog.done", "Готово"),
    ("ru", "result.imported.one", "Импортировано сеансов в «{name}»: {count}."),
    ("ru", "result.imported.other", "Импортировано сеансов в «{name}»: {count}."),
    ("ru", "result.omitted.one", "Более старые беседы ({count}) превысили лимит импорта и не были импортированы."),
    ("ru", "result.omitted.other", "Более старые беседы ({count}) превысили лимит импорта и не были импортированы."),
    ("ru", "result.skipped.one", "Не удалось импортировать бесед: {count}."),
    ("ru", "result.skipped.other", "Не удалось импортировать бесед: {count}."),
    ("ru", "result.reusedExport", "Этот экспорт создан {time}. Более поздние чаты в него не входят."),
    ("ru", "error.missing-manifest", "Это не экспорт DeepSeek: отсутствует manifest.json."),
    ("ru", "error.missing-index", "Это не экспорт DeepSeek: chat_session_index.json отсутствует или не читается."),
    ("ru", "error.unsupported-version", "Эта версия формата экспорта не поддерживается."),
    ("ru", "error.unreadable-archive", "Файл не является читаемым ZIP-архивом."),
    ("ru", "error.no-conversations", "В экспорте нет бесед, которые можно импортировать."),
    ("ru", "error.too-large", "Файл слишком большой: лимит {limit}."),
    ("ru", "error.workspace-not-found", "Выбранное рабочее пространство больше не существует. Выберите другое."),
    ("ru", "error.busy", "Уже выполняется другой импорт. Повторите попытку позже."),
    ("ru", "error.signed-out", "Срок действия входа в DeepSeek истёк. Войдите снова."),
    ("ru", "error.no-chat-account", "У этого аккаунта DeepSeek нет истории чатов."),
    ("ru", "error.account-request-failed", "Не удалось связаться с DeepSeek. Повторите попытку позже."),
    ("ru", "error.export-failed", "DeepSeek не удалось экспортировать чаты. Повторите попытку позже."),
    ("ru", "error.export-timeout", "Экспорт ещё не завершён. Нажмите «Импорт» позже, чтобы продолжить ожидание."),
    ("ru", "error.download-failed", "Не удалось скачать экспорт. Повторите попытку."),
    ("ru", "error.staging-failed", "Не удалось сохранить экспорт на диск. Проверьте свободное место и повторите попытку."),
    ("ru", "error.upload-failed", "Ошибка загрузки: {message}"),
    ("ru", "error.request-failed", "Ошибка запроса на импорт: {message}"),
    ("ru", "error.unknown", "Ошибка импорта: {message}"),
    ("pt", "settings.title", "Importar conversas do DeepSeek"),
    ("pt", "settings.description", "Importe suas conversas da sua conta DeepSeek ou de um ZIP exportado do site do DeepSeek e continue-as no DeepSeek Harness."),
    ("pt", "settings.action", "Importar"),
    ("pt", "dialog.title", "Importar conversas do DeepSeek"),
    ("pt", "dialog.drop", "Solte um arquivo ZIP aqui ou clique para escolher"),
    ("pt", "dialog.dropActive", "Solte para escolher este arquivo"),
    ("pt", "dialog.dropHint", "deepseek_data-*.zip, exportado do site do DeepSeek"),
    ("pt", "dialog.source", "Importar de"),
    ("pt", "dialog.sourceAccount", "Da conta"),
    ("pt", "dialog.sourceFile", "Enviar arquivo ZIP"),
    ("pt", "dialog.accountFallback", "Conta DeepSeek"),
    ("pt", "dialog.accountSignedOut", "Entre no DeepSeek para importar suas conversas diretamente."),
    ("pt", "dialog.signIn", "Entrar"),
    ("pt", "dialog.file", "Arquivo exportado"),
    ("pt", "dialog.changeFile", "Alterar"),
    ("pt", "dialog.workspace", "Importar para"),
    ("pt", "dialog.chooseWorkspace", "Escolher espaço de trabalho"),
    ("pt", "dialog.oneTimeNote", "A importação é feita uma única vez. Conversas posteriores no site do DeepSeek não são sincronizadas automaticamente."),
    ("pt", "dialog.limitNote", "Cada importação traz as conversas atualizadas mais recentemente, até o limite de {count}. Importar de novo pode criar sessões duplicadas."),
    ("pt", "dialog.cancel", "Cancelar"),
    ("pt", "dialog.close", "Fechar"),
    ("pt", "dialog.import", "Importar"),
    ("pt", "dialog.importing", "Importando…"),
    ("pt", "dialog.importingCount", "Importando {done}/{total}"),
    ("pt", "dialog.uploading", "Enviando {percent}%"),
    ("pt", "dialog.requestingExport", "Solicitando a exportação das suas conversas…"),
    ("pt", "dialog.waitingExport", "O DeepSeek está exportando suas conversas…"),
    ("pt", "dialog.waitingExportHint", "Um histórico longo pode levar alguns minutos. A exportação continua se você fechar esta janela; clique em Importar novamente para retomá-la."),
    ("pt", "dialog.downloading", "Baixando {percent}%"),
    ("pt", "dialog.downloadingSize", "Baixando, {size} recebidos"),
    ("pt", "dialog.done", "Concluído"),
    ("pt", "result.imported.one", "{count} sessão importada em {name}."),
    ("pt", "result.imported.other", "{count} sessões importadas em {name}."),
    ("pt", "result.omitted.one", "{count} conversa mais antiga excedeu o limite de importação e não foi importada."),
    ("pt", "result.omitted.other", "{count} conversas mais antigas excederam o limite de importação e não foram importadas."),
    ("pt", "result.skipped.one", "Não foi possível importar {count} conversa."),
    ("pt", "result.skipped.other", "Não foi possível importar {count} conversas."),
    ("pt", "result.reusedExport", "Esta exportação foi criada em {time}. Conversas posteriores não estão incluídas."),
    ("pt", "error.missing-manifest", "Isto não é uma exportação do DeepSeek: falta o manifest.json."),
    ("pt", "error.missing-index", "Isto não é uma exportação do DeepSeek: falta o chat_session_index.json ou ele não pode ser lido."),
    ("pt", "error.unsupported-version", "Esta versão do formato de exportação não é compatível."),
    ("pt", "error.unreadable-archive", "O arquivo não é um ZIP legível."),
    ("pt", "error.no-conversations", "A exportação não contém conversas que possam ser importadas."),
    ("pt", "error.too-large", "O arquivo é grande demais: o limite é {limit}."),
    ("pt", "error.workspace-not-found", "O espaço de trabalho escolhido não existe mais. Escolha outro."),
    ("pt", "error.busy", "Outra importação está em andamento. Tente novamente mais tarde."),
    ("pt", "error.signed-out", "Seu login no DeepSeek expirou. Entre novamente."),
    ("pt", "error.no-chat-account", "A conta DeepSeek conectada não tem histórico de conversas."),
    ("pt", "error.account-request-failed", "Não foi possível conectar ao DeepSeek. Tente novamente mais tarde."),
    ("pt", "error.export-failed", "O DeepSeek não conseguiu exportar suas conversas. Tente novamente mais tarde."),
    ("pt", "error.export-timeout", "A exportação ainda não terminou. Clique em Importar novamente mais tarde para continuar aguardando."),
    ("pt", "error.download-failed", "Não foi possível baixar a exportação. Tente novamente."),
    ("pt", "error.staging-failed", "Não foi possível salvar a exportação no disco. Verifique o espaço livre e tente novamente."),
    ("pt", "error.upload-failed", "Falha no envio: {message}"),
    ("pt", "error.request-failed", "Falha na solicitação de importação: {message}"),
    ("pt", "error.unknown", "Falha na importação: {message}"),
];

/// Match a BCP 47/POSIX tag by primary language subtag. Unsupported tags use English,
/// matching the client locale fallback chain.
pub fn language_tag(tag: &str) -> &'static str {
    let primary = tag
        .split(['-', '_', '.'])
        .next()
        .unwrap_or("en")
        .to_ascii_lowercase();
    match primary.as_str() {
        "zh" => "zh",
        "ja" => "ja",
        "es" => "es",
        "fr" => "fr",
        "de" => "de",
        "ru" => "ru",
        "pt" => "pt",
        _ => "en",
    }
}

/// Look up one key in one exact dictionary language.
pub fn lookup_exact(language: &str, key: &str) -> Option<&'static str> {
    MESSAGES
        .iter()
        .find(|&&(l, k, _)| l == language && k == key)
        .map(|&(_, _, message)| message)
}

/// Look up a key with the oracle runtime's English fallback and final key echo.
pub fn lookup(language: &str, key: &str) -> String {
    let language = language_tag(language);
    lookup_exact(language, key)
        .or_else(|| lookup_exact("en", key))
        .unwrap_or(key)
        .to_owned()
}

fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Substitute `{name}` placeholders in one left-to-right pass. Unknown
/// placeholders remain verbatim and substituted text is never rescanned.
pub fn interpolate(template: &str, args: &[(&str, &str)]) -> String {
    let bytes = template.as_bytes();
    let mut out = String::with_capacity(template.len());
    let mut copied = 0;
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] != b'{' {
            at += 1;
            continue;
        }
        let mut end = at + 1;
        while end < bytes.len() && is_word_byte(bytes[end]) {
            end += 1;
        }
        if end == at + 1 || end >= bytes.len() || bytes[end] != b'}' {
            at += 1;
            continue;
        }
        let name = &template[at + 1..end];
        out.push_str(&template[copied..at]);
        match args.iter().find(|(arg, _)| *arg == name) {
            Some((_, value)) => out.push_str(value),
            None => out.push_str(&template[at..=end]),
        }
        at = end + 1;
        copied = at;
    }
    out.push_str(&template[copied..]);
    out
}

/// Locale-owned translator for the importer namespace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImportCopy {
    language: &'static str,
}

impl ImportCopy {
    pub fn new(language_tag_or_locale: &str) -> Self {
        Self {
            language: language_tag(language_tag_or_locale),
        }
    }

    pub const fn language(self) -> &'static str {
        self.language
    }

    pub fn t(self, key: &str) -> String {
        lookup(self.language, key)
    }

    pub fn t_with(self, key: &str, args: &[(&str, &str)]) -> String {
        interpolate(&self.t(key), args)
    }
}

/// Select the explicit `.one` / `.other` key form used by the oracle.
pub fn plural_key(base: &str, count: u64) -> String {
    format!("{base}.{}", if count == 1 { "one" } else { "other" })
}

/// Byte count as compact user-facing size text (`312B`, `4.2KB`, `1.5MB`, `2.4GB`).
pub fn file_size_text(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes}B");
    }
    let kb = bytes as f64 / 1024.0;
    if kb < 1024.0 {
        return format!(
            "{}KB",
            if kb < 10.0 {
                format!("{kb:.1}")
            } else {
                kb.round().to_string()
            }
        );
    }
    let mb = kb / 1024.0;
    if mb < 1024.0 {
        return format!(
            "{}MB",
            if mb < 10.0 {
                format!("{mb:.1}")
            } else {
                mb.round().to_string()
            }
        );
    }
    let gb = mb / 1024.0;
    format!(
        "{}GB",
        if gb < 10.0 {
            format!("{gb:.1}")
        } else {
            gb.round().to_string()
        }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dictionaries_have_complete_key_sets() {
        let zh: std::collections::BTreeSet<_> = MESSAGES
            .iter()
            .filter(|&&(l, _, _)| l == "zh")
            .map(|&(_, k, _)| k)
            .collect();
        assert_eq!(zh.len(), 56);
        for language in ["en", "ja", "es", "fr", "de", "ru", "pt"] {
            let keys: std::collections::BTreeSet<_> = MESSAGES
                .iter()
                .filter(|&&(l, _, _)| l == language)
                .map(|&(_, k, _)| k)
                .collect();
            assert_eq!(keys, zh, "{language}");
        }
    }

    #[test]
    fn exact_oracle_copy_and_fallback() {
        assert_eq!(lookup("en", "settings.title"), "Import DeepSeek chats");
        assert_eq!(lookup("zh-CN", "dialog.title"), "导入 DeepSeek 会话");
        assert_eq!(lookup("unknown", "missing.key"), "missing.key");
    }

    #[test]
    fn interpolation_is_single_pass() {
        assert_eq!(
            interpolate("{a} {missing} {b}", &[("a", "{b}"), ("b", "x")]),
            "{b} {missing} x"
        );
    }

    #[test]
    fn file_size_matches_compact_units() {
        assert_eq!(file_size_text(312), "312B");
        assert_eq!(file_size_text(4_300), "4.2KB");
        assert_eq!(file_size_text(1_572_864), "1.5MB");
        assert_eq!(file_size_text(2_577_000_000), "2.4GB");
    }
}
