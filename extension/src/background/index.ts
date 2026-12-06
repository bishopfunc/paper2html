// service worker。アイコンが押されたら、タブの URL を確かめて、右隣の新しいタブで viewer を開く（設計書 7 章「ワンクリック変換」、ADR-0003）。

import { viewerUrlFor, withClickedAt } from './url.ts';

chrome.action.onClicked.addListener((tab) => {
  // 押した時刻は、最初の await より前に取る。1 秒の目標はこの時刻から数える（ADR-0020）。
  const clickedAt = Date.now();
  void openViewer(tab, clickedAt);
});

async function openViewer(tab: chrome.tabs.Tab, clickedAt: number): Promise<void> {
  const fileAccessAllowed =
    tab.url === undefined || tab.url === '' ? await chrome.extension.isAllowedFileSchemeAccess() : true;
  const url = viewerUrlFor(tab.url, chrome.runtime.getURL('viewer.html'), fileAccessAllowed);
  if (url === null) return;
  const props: chrome.tabs.CreateProperties = { url: withClickedAt(url, clickedAt), index: tab.index + 1 };
  if (tab.id !== undefined) props.openerTabId = tab.id;
  await chrome.tabs.create(props);
}
