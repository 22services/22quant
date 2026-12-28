# Macro and market data of Addenda AU, AV and AW

`q22 fetch-macro` downloads everything here except `metals_hist.csv`. Nothing else is committed: some sources do not allow republishing.

| File | What | Source |
|---|---|---|
| `px.csv` | daily closes: S&P 500, FTSE 100, DAX, CAC 40, Nikkei 225, ASX 200, All Ordinaries, gold, silver, WTI, USO, bitcoin, ether | Yahoo Finance |
| `fx.csv` | US dollars per unit, daily since 1971; the euro is the German mark at its fixed rate before 1999 | Bank for International Settlements, data.bis.org |
| `neer_*.csv` | trade-weighted exchange rates (nominal, narrow): monthly average, end of month, euro area | Bank for International Settlements |
| `gdp.csv`, `cpi.csv` | growth and inflation over a year, % | OECD, sdmx.oecd.org |
| `rate3m.csv`, `call.csv`, `shares.csv` | 3-month and overnight rates, share price indices (monthly averages) | OECD |
| `y10.csv` | ten-year US Treasury yield, constant maturity, daily since 1962 (`RIFLGFCY10_N.B` of release H.15); used by REBALANCERS only | Federal Reserve, www.federalreserve.gov/datadownload |
| `y2.csv` | two-year government yields, end of month | Federal Reserve, Deutsche Bundesbank, Bank of England, Japan Ministry of Finance, Bank of Canada, Reserve Bank of Australia, Sveriges Riksbank, Swiss National Bank |
| `metals_hist.csv` | gold (from April 1975) and silver futures, price of the contract held, to September 2000 | Rob Carver, github.com/robcarver17/pysystemtrade (GPL-3) |

The run recorded in `research/PREREGISTRATION.md` used the download of 2026-12-28, 10:20 UTC (`y10.csv` added the same day; a second download of everything else was identical):

```
0b3e9b9a017f87010e4b9b7c5ef7fe15139d6a33e7072f63cd20e50b178cfe0b  call.csv
8eb4060665cc8340ef3c93db5379b709bb8c1287c9e1efaa733c811dc56c2ec4  cpi.csv
a35a8b1d9f926377e2ef21d65fc5a91198d0a0255f8fe35bb15302db5a092e1c  fx.csv
d965abd24aa0f3e0d5f6cedb6ee9bac8f93a7d4fb82fb02f28a34bcfc8641b4f  gdp.csv
5f9833f6b9ab330aa50b6808905c1b48ba4e101b3831225803b1b7f78dd18f1a  metals_hist.csv
e38f81b12297426c01e871920de09b8dd00007854ec645bcd04681b9d09b1964  neer_end.csv
10558ed1be1c6b9d2920a1bf653dcc2b2a99f5cb6a2cfb2465fbd4705752ceeb  neer_euro.csv
ac0a7fd3175b01de26794b7fcd134d3d2970ae4ce1d09aa194e5d0cd238673d4  neer_month.csv
cd6707f5ca716db96636d8d77351efb395a50fe99c723d0750fbb9bf0be9bbd4  px.csv
69041d50ff44f7b288a44eb51d78fd96eb5c0f694b027b06fd16ceaa193a5c24  rate3m.csv
5e004eebb219424c57ff875af6ebc5cf9f69603cf7b61ea735837a7051dc7f45  shares.csv
c68eba5b3a76528d3b8dc795aa34d3829ff1fa43316e5bbff3e973fb51baa018  y2.csv
92fac1ee3f394f2a4a867dd7f3745d8268ff31078e18fe0589fde3f68aca0f7c  y10.csv
```
