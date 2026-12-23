window.__ModuleLoader__.load({
  id: "dsh-g10-client-probe",
  factory: (require) => {
    var module = { exports: {} }
    var exports = module.exports
    exports.inject = ["slots"]
    exports.apply = function apply(ctx) {
      var applyTime = { localeVisible: null, registerThrew: null, registerError: null }
      try {
        var loc = ctx.get && ctx.get("locale")
        applyTime.localeVisible = !!loc
        if (loc && typeof loc.register === "function") {
          try {
            loc.register("g10-applytime-probe", { "settings.label": "probe" })
            applyTime.registerThrew = false
          } catch (registerError) {
            applyTime.registerThrew = true
            applyTime.registerError = String(registerError && registerError.message || registerError)
          }
        }
      } catch (getError) {
        applyTime.localeVisible = "error:" + String(getError && getError.message || getError)
      }
      var captureSeq = 0
      var runtimeId = Math.random().toString(36).slice(2, 10)
      var registrations = []
      var triggeredTimer = null
      var lastTriggeredCapture = 0
      function scheduleTriggeredCollect() {
        if (performance.now() < 5000) return
        if (triggeredTimer !== null) return
        triggeredTimer = setTimeout(function() {
          triggeredTimer = null
          if (performance.now() - lastTriggeredCapture < 3500) {
            scheduleTriggeredCollect()
            return
          }
          lastTriggeredCapture = performance.now()
          collect()
        }, 500)
      }
      function stackText() {
        try { throw new Error("registration-stack") } catch (error) { return String(error && error.stack || error) }
      }
      function registrationRow(method, args) {
        var first = args[0]
        var second = args[1]
        registrations.push({
          method: method,
          name: method === "register" && first && typeof first === "object" ? first.name : typeof first === "string" ? first : undefined,
          key: first && typeof first === "object" ? first.key : undefined,
          id: first && typeof first === "object" ? first.id : undefined,
          label: first && typeof first === "object" ? first.label : undefined,
          hasComponent: typeof second === "function",
          stack: stackText().slice(0, 2000)
        })
        scheduleTriggeredCollect()
      }
      try {
        if (ctx.slots && typeof ctx.slots.register === "function" && !ctx.slots.__g10ProbeWrapped) {
          var originalRegister = ctx.slots.register.bind(ctx.slots)
          var originalInject = typeof ctx.slots.inject === "function" ? ctx.slots.inject.bind(ctx.slots) : null
          ctx.slots.register = function () { registrationRow("register", arguments); return originalRegister.apply(null, arguments) }
          if (originalInject) ctx.slots.inject = function () { registrationRow("inject", arguments); return originalInject.apply(null, arguments) }
          Object.defineProperty(ctx.slots, "__g10ProbeWrapped", { value: true })
        }
      } catch (error) {
        registrations.push({ method: "wrap-error", stack: String(error && error.stack || error) })
      }
      function textOf(element) {
        var text = element.innerText || element.textContent || ""
        return text.replace(/\s+/g, " ").trim().slice(0, 240)
      }
      function collectDom() {
        var rows = []
        var all = document.querySelectorAll("body *")
        for (var i = 0; i < all.length && rows.length < 500; i++) {
          var el = all[i]
          if (el.id === "g10-client-probe") continue
          if (el.children && el.children.length > 0) continue
          var text = textOf(el)
          if (!text) continue
          var rect = el.getBoundingClientRect ? el.getBoundingClientRect() : { x: 0, y: 0, width: 0, height: 0 }
          var style = window.getComputedStyle ? window.getComputedStyle(el) : null
          var visible = !!(rect.width || rect.height) && (!style || (style.display !== "none" && style.visibility !== "hidden"))
          var slots = []
          for (var parent = el.parentElement; parent; parent = parent.parentElement) {
            var slot = parent.getAttribute && parent.getAttribute("data-slot")
            if (slot && slots.indexOf(slot) < 0) slots.push(slot)
          }
          rows.push({
            tag: el.tagName ? el.tagName.toLowerCase() : "unknown",
            id: el.id || undefined,
            cls: typeof el.className === "string" ? el.className.slice(0, 100) : undefined,
            text: text,
            visible: visible,
            slots: slots,
            rect: [Math.round(rect.x), Math.round(rect.y), Math.round(rect.width), Math.round(rect.height)]
          })
        }
        return rows
      }
      function collectEnvironment() {
        var styles = []
        var nodes = document.querySelectorAll("style")
        for (var i = 0; i < nodes.length; i++) {
          styles.push({
            id: nodes[i].id || undefined,
            plugin: nodes[i].getAttribute("data-plugin") || undefined,
            length: (nodes[i].textContent || "").length
          })
        }
        var htmlAttrs = {}
        if (document.documentElement) {
          for (var j = 0; j < document.documentElement.attributes.length; j++) {
            var attr = document.documentElement.attributes[j]
            if (attr.name.indexOf("data-") === 0) htmlAttrs[attr.name] = attr.value
          }
        }
        var computed = window.getComputedStyle && document.documentElement ? window.getComputedStyle(document.documentElement) : null
        var bodyComputed = window.getComputedStyle && document.body ? window.getComputedStyle(document.body) : null
        var vars = {}
        var names = ["--dsw-alias-bg-base", "--dsw-alias-bg-layer-1", "--dsw-alias-brand-primary", "--dsw-alias-label-primary", "--dsw-specific-sidebar-fill"]
        for (var k = 0; k < names.length; k++) vars[names[k]] = computed ? computed.getPropertyValue(names[k]).trim() : ""
        return {
          htmlAttrs: htmlAttrs,
          styles: styles,
          cssVars: vars,
          bodyBackgroundImage: bodyComputed ? bodyComputed.backgroundImage : ""
        }
      }
      function collect() {
        captureSeq++
        var snapshot = null
        var snapshotError = null
        try {
          snapshot = ctx.slots && typeof ctx.slots.snapshot === "function" ? ctx.slots.snapshot() : null
        } catch (error) {
          snapshotError = String(error && error.stack || error)
        }
        var configForms = { available: false }
        try {
          var cf = ctx.get && ctx.get("configForms")
          if (cf && typeof cf.describe === "function") {
            var mirrorSnap = cf.describe().getSnapshot()
            configForms = {
              available: true,
              status: mirrorSnap && mirrorSnap.status,
              namespaces: mirrorSnap && mirrorSnap.view && mirrorSnap.view.namespaces ? mirrorSnap.view.namespaces.map(function(n){return n.ns}) : []
            }
          }
        } catch (error) {
          configForms = { available: false, error: String(error && error.message || error) }
        }
        var payload = JSON.stringify({
          schema: "dsh.client-half.probe/v1",
          captureSeq: captureSeq,
          runtimeId: runtimeId,
          href: location.origin + location.pathname,
          time: Date.now(),
          snapshot: snapshot,
          snapshotError: snapshotError,
          registrations: registrations,
          environment: collectEnvironment(),
          dom: collectDom(),
          configForms: configForms,
          applyTime: applyTime
        })
        var pre = document.getElementById("g10-client-probe")
        if (!pre) {
          pre = document.createElement("pre")
          pre.id = "g10-client-probe"
          pre.style.display = "none"
          document.body.appendChild(pre)
        }
        pre.textContent = payload
        var h = window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.dshBridge
        if (h) {
          var chunkSize = 1200
          var count = Math.ceil(payload.length / chunkSize)
          for (var i = 0; i < count; i++) {
            h.postMessage(JSON.stringify({
              kind: "slotError",
              key: "g10-client-probe:" + runtimeId + ":" + captureSeq + ":" + i + ":" + count,
              message: payload.slice(i * chunkSize, (i + 1) * chunkSize),
              abdicated: false
            }))
          }
        }
      }
      window.__g10ClientProbeCollect = collect
      setTimeout(collect, 5000)
      setTimeout(collect, 10000)
      setTimeout(collect, 15000)
    }
    return module.exports
  },
})
