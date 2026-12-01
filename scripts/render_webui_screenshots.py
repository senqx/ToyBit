#!/usr/bin/env python3
"""Render documentation previews of the current ToyBit web UI.

Requires Python Playwright and a locally installed Chromium. The UI is the real
web/index.html file; JSON-RPC is mocked with clearly illustrative sample data.
These screenshots are layout previews, not evidence from a live node.
"""
from pathlib import Path
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "docs" / "screenshots"

MOCK_RPC = r"""
<script>
window.fetch = async (_url, opts={}) => {
  const req = JSON.parse(opts.body || '{}');
  const m = req.method;
  const tx = {hash:'b'.repeat(64),is_genesis_allocation:false,input_count:1,
    outputs:[{amount:50,recipient:'c'.repeat(64)},{amount:50,recipient:'d'.repeat(64)}]};
  let value;
  if (m === 'status') value={height:8,tip_hash:'a'.repeat(64),difficulty_bits:16,
    peer_count:2,peers:['127.0.0.1:9001','127.0.0.1:9101'],mempool_count:1};
  else if (m === 'blocks') value=[
    {height:7,hash:'7'.repeat(64),previous_hash:'6'.repeat(64),tx_commitment:'8'.repeat(64),timestamp:1796112000,difficulty_bits:16,nonce:18531,transaction_count:1,transactions:[tx]},
    {height:6,hash:'6'.repeat(64),previous_hash:'5'.repeat(64),tx_commitment:'9'.repeat(64),timestamp:1796111000,difficulty_bits:16,nonce:9201,transaction_count:0,transactions:[]},
    {height:5,hash:'5'.repeat(64),previous_hash:'4'.repeat(64),tx_commitment:'a'.repeat(64),timestamp:1796110000,difficulty_bits:16,nonce:7712,transaction_count:2,transactions:[tx,tx]}];
  else if (m === 'mempool') value=[tx];
  else if (m === 'balance') value=300;
  else if (m === 'create-wallet') value={address:'a'.repeat(64),privateKey:'b'.repeat(64)};
  else if (m === 'send') value={hash:'e'.repeat(64),status:'Transaction created'};
  else if (m === 'mine') value={hash:'f'.repeat(64),status:'Block mined'};
  else value={status:'ok'};
  return {ok:true,json:async()=>({jsonrpc:'2.0',result:value,id:req.id})};
};
</script>
"""


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    html = (ROOT / "web" / "index.html").read_text(encoding="utf-8")
    html = html.replace("const API = window.location.origin;", 'const API = "http://mock";')
    html = html.replace("</head>", MOCK_RPC + "</head>")
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(headless=True, executable_path="/usr/bin/chromium", args=["--no-sandbox"])
        page = browser.new_page(viewport={"width": 1440, "height": 1000}, device_scale_factor=1)
        page.set_content(html, wait_until="load")
        page.wait_for_timeout(250)
        page.screenshot(path=str(OUT / "01_overview.png"), full_page=True)
        page.get_by_role("button", name="Wallet").click()
        page.get_by_role("button", name="＋ Create wallet").click()
        page.wait_for_timeout(150)
        page.screenshot(path=str(OUT / "02_wallet.png"), full_page=True)
        page.wait_for_timeout(3600)  # Let the transient wallet-created toast disappear.
        page.get_by_role("button", name="Block explorer").click()
        page.get_by_role("button", name="Details").first.click()
        page.screenshot(path=str(OUT / "03_explorer.png"), full_page=True)
        page.get_by_role("button", name="Network").click()
        page.screenshot(path=str(OUT / "04_network.png"), full_page=True)
        page.get_by_role("button", name="Mining").click()
        page.screenshot(path=str(OUT / "05_mining.png"), full_page=True)
        page.set_viewport_size({"width": 390, "height": 844})
        page.get_by_role("button", name="Wallet").click()
        page.screenshot(path=str(OUT / "06_mobile_wallet.png"), full_page=True)
        browser.close()


if __name__ == "__main__":
    main()
