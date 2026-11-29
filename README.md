# Custom x86-64 OS

Rustで開発している実験的な x86-64 自作 OS です。  
まずは標準的な構成で OS の基本機能（メモリ管理、割り込み、タイマー、USB/xHCI などのデバイスドライバ）を着実に実装・動作させることを目標としています。

---

## 現在の実装状況（Features）

- **ブート・初期化 (`boot`)**
    - Multiboot2 情報構造体の解析
    - メモリマップの取得・ダンプ（Conventional RAM / Reserved 領域の判別）
    - フレームバッファコンソール出力（`println!`）
- **シリアル通信・ロギング (`drivers::serial`)**
    - COM1 シリアルポートの初期化および出力（`serialprint!` / `serialprintln!`）
    - 例外・パニック時の緊急ロギング（`emergency_write_fmt`）
- **例外処理・パニック (`arch::x86_64::idt`)**
    - IDT / ISR による CPU 例外ハンドリング（`#UD` Invalid Opcode、`#PF` Page Fault など）
    - パニック発生時のシリアルログ出力および安全停止（`halt`）
- **ACPI 解析 (`arch::x86_64::acpi`)**
    - RSDP / XSDT の探索・テーブル列挙（`FACP`, `APIC`, `HPET`, `MCFG`, `WAET`, `BGRT`）
    - FADT / DSDT の `_S5_` パースによる ACPI シャットダウン

---

## 今後のロードマップ（Roadmap）

- [ ] 標準的なページテーブル管理と物理・仮想メモリアロケータ（フレームアロケータ / ヒープ）
- [ ] Local APIC / IOAPIC とタイマー割り込み（HPET / APIC Timer）
- [ ] PCI / PCIe（MCFG）デバイスの列挙
- [ ] USB ホストコントローラ（xHCI）および基本デバイスのサポート
- [ ] キーボード入力と簡易カーネルシェル
