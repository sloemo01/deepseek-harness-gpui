# Official plugin recommendation cards

`Card` holds one card's state: what is known of the plugin, the recorded decision and the running action. `render` draws it. The app sends the lookups and actions, and passes each lookup's number back to `finish_lookup`, which drops an older answer. A `Catalog` is shared by all cards, so a card shown again has its text at once.
