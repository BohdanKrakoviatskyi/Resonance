// Reads the client id and the token off the page's own api-v2 requests.
(() => {
  if (window !== window.top) return;
  let captured = false;
  const inspect = (rawUrl, headers) => {
    if (captured) return;
    try {
      const url = new URL(rawUrl, location.href);
      if (url.hostname !== 'api-v2.soundcloud.com') return;
      const clientId = url.searchParams.get('client_id') || '';
      const match = (headers.get('Authorization') || '').match(/^(?:OAuth|Bearer)\s+(.+)$/i);
      if (!clientId || !match) return;
      captured = true;
      window.ipc.postMessage(JSON.stringify({ clientId, token: match[1] }));
    } catch (_) {}
  };
  const originalFetch = window.fetch;
  window.fetch = function (input, init) {
    const headers = new Headers(input instanceof Request ? input.headers : undefined);
    if (init && init.headers) {
      new Headers(init.headers).forEach((value, key) => headers.set(key, value));
    }
    inspect(input instanceof Request ? input.url : input, headers);
    return originalFetch.apply(this, arguments);
  };
  const originalOpen = XMLHttpRequest.prototype.open;
  const originalSetHeader = XMLHttpRequest.prototype.setRequestHeader;
  XMLHttpRequest.prototype.open = function (method, url) {
    this.__signInUrl = url;
    this.__signInHeaders = new Headers();
    return originalOpen.apply(this, arguments);
  };
  XMLHttpRequest.prototype.setRequestHeader = function (name, value) {
    try {
      this.__signInHeaders.set(name, value);
      inspect(this.__signInUrl, this.__signInHeaders);
    } catch (_) {}
    return originalSetHeader.apply(this, arguments);
  };
})();
