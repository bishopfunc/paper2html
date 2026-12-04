// service worker。アイコンが押されたら、タブの URL を確かめて、右隣の新しいタブで viewer を開く（設計書 7 章「ワンクリック変換」、ADR-0003）。

import { viewerUrlFor } from './url.ts';

chrome.action.onClicked.addListener((tab) => {
  void openViewer(tab);
});

async function openViewer(tab: chrome.tabs.Tab): Promise<void> {
  const fileAccessAllowed =
    tab.url === undefined || tab.url === '' ? await chrome.extension.isAllowedFileSchemeAccess() : true;
  const url = viewerUrlFor(tab.url, chrome.runtime.getURL('viewer.html'), fileAccessAllowed);
  if (url === null) return;
  const props: chrome.tabs.CreateProperties = { url, index: tab.index + 1 };
  if (tab.id !== undefined) props.openerTabId = tab.id;
  await chrome.tabs.create(props);
}
