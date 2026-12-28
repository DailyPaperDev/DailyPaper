(() => {
  'use strict';

  const measurementId = '__DAILYPAPER_GA_MEASUREMENT_ID__';
  const debugMode = __DAILYPAPER_GA_DEBUG_MODE__;
  const statusUrl = new URL('./status', window.location.href);
  const disableKey = `ga-disable-${measurementId}`;
  let isReady = false;
  let hasSentBatch = false;

  const cidFromUrl = new URLSearchParams(window.location.search).get('cid');
  const hasValidClientId = Boolean(cidFromUrl && /^[0-9]{1,16}\.[0-9]{1,16}$/.test(cidFromUrl));
  if (hasValidClientId) {
    document.cookie = `_ga=GA1.1.${cidFromUrl}; path=/; max-age=63072000; samesite=lax`;
  }
  const pastSessionEpoch = Math.floor(Date.now() / 1000) - 86400;
  const measurementSuffix = measurementId.startsWith('G-') ? measurementId.slice(2) : measurementId;
  document.cookie = `_ga_${measurementSuffix}=GS1.1.${pastSessionEpoch}.1.0.${pastSessionEpoch}.0; path=/; max-age=63072000; samesite=lax`;

  window.dataLayer = window.dataLayer || [];
  window.gtag = function gtag() {
    window.dataLayer.push(arguments);
  };
  window[disableKey] = true;

  const tagConfig = {
    send_page_view: false,
    allow_google_signals: false,
    allow_ad_personalization_signals: false,
    ignore_referrer: true,
    page_location: 'http://127.0.0.1/analytics',
  };
  if (hasValidClientId) tagConfig.client_id = cidFromUrl;
  if (debugMode === true) tagConfig.debug_mode = true;
  window.gtag('set', tagConfig);
  window.gtag('js', new Date());
  window.gtag('config', measurementId, tagConfig);

  function post(path, body) {
    return fetch(new URL(path, window.location.href), {
      method: 'POST',
      headers: { 'Content-Type': 'text/plain;charset=UTF-8' },
      body,
      cache: 'no-store',
      credentials: 'omit',
      keepalive: true,
    }).catch(() => undefined);
  }

  function sendBatch(batch, requestId) {
    if (!isReady || hasSentBatch) return false;
    hasSentBatch = true;
    window[disableKey] = false;

    const processedEvents = new Set();
    let acknowledged = false;
    const onProcessed = (eventIndex) => {
      if (processedEvents.has(eventIndex) || acknowledged) return;
      processedEvents.add(eventIndex);
      if (processedEvents.size < batch.events.length) return;

      acknowledged = true;
      window[disableKey] = true;
      void post(`./ack/${encodeURIComponent(requestId)}`, 'processed');
    };

    batch.events.forEach((event, eventIndex) => {
      window.gtag('event', event.name, {
        ...event.params,
        send_to: measurementId,
        event_callback: () => onProcessed(eventIndex),
        event_timeout: 5000,
      });
    });

    return true;
  }

  Object.defineProperty(window, '__DAILYPAPER_GA__', {
    configurable: false,
    enumerable: false,
    writable: false,
    value: Object.freeze({ sendBatch }),
  });

  const script = document.createElement('script');
  script.async = true;
  script.src = `https://www.googletagmanager.com/gtag/js?id=${encodeURIComponent(measurementId)}`;
  script.addEventListener('load', () => {
    isReady = true;
    void post(statusUrl.pathname, 'ready');
  }, { once: true });
  script.addEventListener('error', () => {
    void post(statusUrl.pathname, 'load_failed');
  }, { once: true });
  document.head.appendChild(script);
})();
