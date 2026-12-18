# iPixel Color LED matrix: BLE protocol

Source: decompiled Android app `com.wifiled.ipixels` 3.8.1 (jadx output in `src/sources/`, dexdump smali in `dex/classes*.txt`).
File references are relative to `src/sources/com/wifiled/` unless stated otherwise. Line numbers are jadx output lines.

Conventions in this document:

- Bytes are hex. `LE16` / `LE32` = little-endian unsigned integer.
- "Uncertain" marks anything inferred and not proven by code.
- "Device 2" refers to the app's optional second simultaneous connection (`BleManager2`, `sendCompat2`, `*2` methods). It uses the same protocol. A single-device client can ignore it.

---

## 1. Discovery

Source: `ipixels/core/BleManager$bleScanCallback$1.java`, `ipixels/core/AdvertisementParser.java`, `ipixels/ui/adapter/ConnectAdapter.java:192`.

### 1.1 Acceptance rules

A scan result is accepted if either:

1. The advertised device name contains `LED_BLE`. The UI shows the name with the `LED_BLE_` prefix removed.
2. The manufacturer-specific data matches: AD type `0xFF`, company ID `0x5452`, and `mfr[1] == 0x72`. See 1.2.

`AdvertisementParser` walks the standard AD structures `[len][type][data(len-1)]`. It uses:

- type `0x01`: flags (ignored);
- type `0x09`: complete local name;
- type `0xFF`: manufacturer data.

For type `0xFF`, the company ID is read **big-endian** from the first 2 data bytes: `id = data[0]<<8 | data[1]`. This is unlike the Bluetooth SIG convention, which is little-endian. The accepted value is `21586 = 0x5452`, which is ASCII "TR" in air order `54 52`.

### 1.2 Manufacturer data fields

Let `mfr[]` be the bytes after the 2 ID bytes.

| Index | Meaning |
|---|---|
| mfr[0] | `00` |
| mfr[1] | `72` ('r'), required |
| mfr[2], mfr[3] | CID. The app builds the string `takeLast(4, "0000" + dec(mfr[2]) + dec(mfr[3]))`, e.g. `00 01` gives "0001" and `00 23` gives "0035". |
| mfr[4] | PID, as a decimal string with at least 2 digits ("01", "54", "130") |
| mfr[5] | "around" byte (meaning unknown) |
| mfr[6] | "size" byte (meaning unknown) |

For names containing `LED_BLE`, the scan callback also reads raw `scanRecord` offsets. It accepts one of two layouts:

- `[27..30] = 54 52 00 72`: CID = `[31],[32]`, PID = `[33]`, around = `[34]`;
- `[23..26] = 54 52 00 72`: CID = `[27],[28]`, PID = `[29]`, around = `[30]`, size = `[31]`.

### 1.3 CID/PID values that change behaviour

| CID/PID | Effect |
|---|---|
| "0035"/"01", "0001"/"130" | 4-digit password (6 elsewhere). There is a proximity filter: the average of the 4 strongest of the last 8 RSSI samples must be ≥ -52 dBm, unless the password is already stored. A broadcast password is derived from the record: `pwd = (((rec[32]<<8 \| rec[33]) - 18332) ^ 25434) & 0xFFFF`, formatted `%04d`. |
| "0001"/54, 55, 56, 57 | `getLedType` gets an extra weekday byte (3.2). PID 55, 56 and 57 remap the LED type index (3.4). |

### 1.4 Service UUIDs seen in advertisements

The scan does not filter on service UUIDs. The app filters on name and manufacturer data only.

---

## 2. Connection

### 2.1 GATT

Sources: `blelibrary/ble/Options.java`, `blelibrary/ble/BleRequestImpl.java` (541-700), `ipixels/core/BleManager.java` (init ~357).

| Role | UUID |
|---|---|
| Data service | `000000fa-0000-1000-8000-00805f9b34fb` (16-bit `0x00FA`) |
| Write characteristic | `0000fa02-0000-1000-8000-00805f9b34fb` |
| Notify characteristic | not named in code. The app enables notifications on every characteristic of service `00FA` (and `AE00`) that has the NOTIFY (0x10) or INDICATE (0x20) property. It is probably `0xFA03` (uncertain). |

The app sets these with `setUuidService(uuid16To128("00fa"))` and the write UUID `fa02`. The library defaults (`FEE9` service, `d44bc439-...` characteristics) are overridden and not used for display data.

Other services, used for OTA only:

- `0xFEE8`: generic OTA. Notify `003784cf-f7e3-55b4-6c4c-9fd140100a16`, write `013784cf-f7e3-55b4-6c4c-9fd140100a16`.
- `0xAE00`, write `0xAE01`, notify `0xAE02`: JieLi OTA (`com.jieli.jl_bt_ota`, `JLOTA.checkOTA`, called from `ChooseActivity.startOTA`). Only used for firmware updates.

### 2.2 Setup sequence

Source: `ui/ChooseActivity.java` ~1180-1345, `BleManager.java:226`.

1. Connect, then discover services.
2. Enable notifications: write `01 00` (ENABLE_NOTIFICATION_VALUE) to CCCD `0x2902` of each notify/indicate characteristic. The app sleeps 200 ms after each descriptor write.
3. `requestMtu(512)`.
4. In `onMtuChanged`, store CID and PID, then send **getLedType** (3.2) with a 5 s timeout. If there is no answer, the app disconnects.
5. On the getLedType response, `setGetLedTypeValue`:
   - maps the type (3.4);
   - if the password flag is set, asks for the password and sends **verifyPwd** (6.6).
6. Send **getHwInfo** (3.1). `OtaUpData.checkIsNeedOta` uses it, and `mcuVersion` selects the text glyph format (5.4).
7. Send **setWeek** (4.4).

### 2.3 Writes, chunking, pacing

Source: `ipixels/core/SendBleDataThread.java`, `BleManager.java:685`.

- Before the MTU exchange, the payload unit is 20 bytes. After it, `perSendDataUnit = 509` (MTU 512 - 3). A client should use `min(509, negotiated MTU - 3)`.
- `SendBleDataThread.addSendTask` splits one protocol frame into consecutive writes of at most 509 bytes. Nothing is added at the BLE level: no per-packet header or sequence number. The device reassembles using the frame's own length field.
- Write type: `gatt.writeCharacteristic` with the characteristic's default write type, i.e. **write with response** (`WRITE_TYPE_DEFAULT`).
- Pacing: the next BLE write is issued only after `onCharacteristicWrite` succeeds (`onWriteSuccess` then `wakeupSendThread`). The timeout per write is `SEND_DATA_MAX_TIMEOUT = 6000 ms`. There is no extra sleep between writes.
- Queueing: frames are sent one after another from a single queue.

### 2.4 Notifications and acks

All device replies arrive as notifications and are passed raw to the pending command's callback. Most acks are 5 bytes:

```
05 00 <cmd_lo> <cmd_hi> <status>
```

For upload commands, the status byte means:

| status | Meaning | App error code |
|---|---|---|
| 0 | invalid command / CRC failure | 10017 |
| 1 | chunk accepted, send the next one | |
| 2 | no space on the device | 10016 |
| 3 | whole transfer complete | |

`BleManager` also treats any notification with `value[0]==05 && value[4]==00` as a failure.

`SendCore.sendDataInnerArrAnswer` is the set of exact 5-byte notifications that an upload loop treats as acks:

```
05 00 02 00 03    05 00 02 00 01    05 00 03 00 01    05 00 04 00 01
05 00 03 00 03    05 00 04 00 03    05 00 00 01 01    05 00 00 01 03
05 00 00 00 02    05 00 00 80 01    05 00 00 80 03    05 00 11 80 01
05 00 11 80 00
```

### 2.5 Integers and CRC

- `ByteUtils.int2byte(i)` gives 4 bytes, little-endian.
- `ByteUtils.short2Bytes(s)` gives `[s>>8, s&0xFF]`, i.e. big-endian. Every call site in this protocol stores `[1]` then `[0]`, so the bytes on the wire are **little-endian**.
- CRC32: `CrcUtils.CRC32.CRC32` → `java.util.zip.CRC32` over the whole array. This is standard CRC-32/ISO-HDLC (zlib):
  - polynomial `0x04C11DB7`, reflected form `0xEDB88320`;
  - init `0xFFFFFFFF`;
  - input and output reflected;
  - xorout `0xFFFFFFFF`.

  The 32-bit value is stored LE.
  - Check value: CRC32("123456789") = `0xCBF43926`, on the wire `26 39 F4 CB`.
  - CRC32(`01 02 03 04`) = `0xB63CFBCD`, on the wire `CD FB 3C B6`.

  In Rust, `crc32fast::hash` gives this value.

### 2.6 Common command frame

```
[len LE16][cmd_lo][cmd_hi][payload...]
```

`len` counts the whole frame, including the 2 length bytes. The command is a 16-bit value. This document writes it as the two bytes in wire order (e.g. `04 80`).

---

## 3. Device information

### 3.1 getHwInfo

`ipixels/core/SendCore.java:1395`

Request:

```
04 00 05 80
```

Response:

| Offset | Value |
|---|---|
| 0-1 | `08 00` |
| 2-3 | `05 80` |
| 4 | b4 (mcu) |
| 5 | b5 |
| 6 | b6 |
| 7 | b7 |

The app derives:

- `mcuVersion = parseInt(dec(b4) + pad2(dec(b5)))`. Example: `08 00 05 80 15 0A 01 02` gives "21" + "10" = 2110.
- Second version string: `dec(b6) + "." + pad2(dec(b7))`, e.g. "1.02". Probably the BLE or WiFi module version (uncertain).
- `AppConfig.mcu` = b4. If mcu == 2, the device has WiFi: ledType is 0 and the frame size is 12288.
- mcu > 4 enables the "space check / playlist" command (6.1).

### 3.2 getLedType (connect handshake)

`SendCore.java:1558`. Also `getLedType2` (1743), which is the same frame sent to device 2.

Request, normal form (8 bytes):

```
08 00 01 80 HH mm ss LL
```

Request when CID = "0001" and PID is 54, 55, 56 or 57 (9 bytes):

```
09 00 01 80 HH mm ss LL WD
```

- `HH mm ss`: current local time, hour 0-23.
- `LL`: language. 1 if the app language contains "zh", else 0.
- `WD`: weekday, Monday = 1 … Sunday = 7.

The device presumably sets its clock from this (uncertain).

Example at 14:05:09, non-Chinese: `08 00 01 80 0E 05 09 00`.

Response: the app accepts it if `len > 9 && r[2] == 01 && r[3] == 80`.

| Offset | Meaning |
|---|---|
| 0-1 | length |
| 2-3 | `01 80` |
| 4 | LED type code (3.4) |
| 5-9 | unknown |
| 10 | password flag. 1 = password required. Only read when the response is ≥ 11 bytes. |

### 3.3 getLedTypeMecha

`SendCore.java:1696`. A variant with the full date, used by the "mecha" product family. The exact trigger was not traced.

```
0B 00 01 80 yy MM dd WD HH mm ss
```

`yy` = year - 2000, `MM` = 1-12, `WD` as in 3.2.

### 3.4 LED type code → panel

Source: `ui/ChooseActivity.setLedType`, `ipixels/AppConfig.java` (`ledSizeMap`).

| Code | ledType index | Note |
|---|---|---|
| 00 | 0 | WiFi model |
| 80 | 0 | |
| 81 | 2 | 21 if CID 0001 / PID 55 |
| 82 | 4 | 22 if PID 56 |
| 83 | 3 | |
| 84 | 1 | |
| 85 | 5 | |
| 86 | 6 | |
| 87 | 7 | |
| 88 | 8 | |
| 89 | 9 | 23 if PID 57 |
| 8A … 93 | 10 … 19 | code - 0x80 |
| 94 | 20 | |
| 95 … A0 | 24 … 35 | code - 0x7D |
| other | | the app disconnects |

ledType index → width × height:

| idx | W×H | idx | W×H | idx | W×H |
|---|---|---|---|---|---|
| 0 | 64×64 | 12 | 128×32 | 24 | 64×64 |
| 1 | 96×16 | 13 | 96×32 | 25 | 96×64 |
| 2 | 32×32 | 14 | 160×32 | 26 | 128×64 |
| 3 | 64×16 | 15 | 192×32 | 27 | 160×64 |
| 4 | 32×16 | 16 | 256×32 | 28 | 192×64 |
| 5 | 64×20 | 17 | 320×32 | 29 | 256×64 |
| 6 | 128×32 | 18 | 384×32 | 30 | 320×64 |
| 7 | 144×16 | 19 | 448×32 | 31 | 384×64 |
| 8 | 192×16 | 20 | 16×16 | 32 | 448×64 |
| 9 | 48×24 | 21 | 32×32 | 33 | 512×64 |
| 10 | 64×32 | 22 | 32×16 | 34 | 576×64 |
| 11 | 96×32 | 23 | 48×24 | 35 | 640×64 |

Derived settings:

- **ledFrameSize**, the upload chunk size: 12288 for codes 00, 80 and 81; 4096 for all others.
- **Default text glyph height**:
  - 16 for code 94;
  - 24 for 89;
  - 32 for 86 and 8A-93;
  - 64 for codes ≥ 95;
  - otherwise 16 (the panel height class).

---

## 4. Simple commands

All simple commands below are sent as one frame. The app ignores the response unless noted. Methods in `ipixels/core/send/BaseSend.java` are interface defaults, called through `SendCore`.

### 4.1 Power on/off

`BaseSend.sendLedOnOff`, BaseSend.java:442

| Byte | Value |
|---|---|
| 0-1 | `05 00` |
| 2-3 | `07 01` |
| 4 | 1 = on, 0 = off |

Example (off): `05 00 07 01 00`.

### 4.2 Brightness

`BaseSend.setLedLight`, BaseSend.java:242

```
05 00 04 80 <brightness>
```

The template default is 50 (`0x32`). The value comes from a seekbar. Its range is likely 0-100, but resources were not available to confirm it (uncertain).

Example (80 %): `05 00 04 80 50`.

### 4.3 Orientation

`BaseSend.setUpsideDown`, BaseSend.java:337

```
05 00 06 80 <v>
```

- The settings toggle sends 0 (normal) or 1 (flipped 180°).
- Another settings screen (`SettingsMainFragment` ~882-897) sends 0, 1, 2 and 3. These are probably 0°, 90°, 180° and 270°, or four orientations (uncertain).

### 4.4 Weekday sync

`BaseSend.setWeek`, BaseSend.java:262

```
05 00 12 80 <weekday>
```

Weekday: Monday = 1 … Sunday = 7 (`DateUtils.getWeekOfDate`). Example (Friday): `05 00 12 80 05`.

Time of day is carried by getLedType (3.2). Date is carried by the clock-mode command (4.5).

### 4.5 Clock mode

`BaseSend.sendColockMode`, BaseSend.java:402. Called from `ui/clock/ColockActivity` with `mode = selectedIndex + 1`.

| Byte | Value |
|---|---|
| 0-1 | `0B 00` |
| 2-3 | `06 01` |
| 4 | clock style, 1-based |
| 5 | 0 if 12-hour, 1 if 24-hour (the parameter `timeScale` = "is 12h") |
| 6 | 1 = show date, 0 = hide |
| 7 | year - 2000 |
| 8 | month, 1-12 |
| 9 | day |
| 10 | weekday, Mon = 1 … Sun = 7 |

Example (style 1, 24 h, show date, Friday 2026-12-18): `0B 00 06 01 01 01 01 1A 0C 12 05`.

### 4.6 Delete all stored programs

`BaseSend.deleteAllData`, BaseSend.java:206

```
04 00 03 80
```

### 4.7 Delete selected slots

`SendCore.sendChannelDelIndex`, SendCore.java:1044

| Byte | Value |
|---|---|
| 0-1 | len LE16 = 6 + n |
| 2-3 | `02 01` |
| 4-5 | n, LE16 |
| 6… | n slot numbers, 1 byte each |

Example (delete slots 2 and 5): `08 00 02 01 02 00 02 05`.

### 4.8 Select / play slots (playlist, space check)

Built in several UI classes:

- `ui/gallery/ImageFragment.java` ~1855-1886, `ui/projection/VideoActivity.java:199`, `ui/text/TextActivity.java:1570` and `ui/subzone/SubzoneListActivity.java:357` (single slot);
- `ui/channel/ChannelListActivity.java:406-467`, `ui/imgtxt/ImageTextListActivity.java:526` and `ui/control/BusinessControlModel.java:98` (list).

The app only sends it when `AppConfig.mcu > 4` (3.1).

| Byte | Value |
|---|---|
| 0 | total length (1 byte; byte 1 is 0) |
| 1 | `00` |
| 2-3 | `08 80` |
| 4 | n = number of slots |
| 5 | `00` |
| 6… | n slot numbers |

Response: `05 00 08 80 01` = OK. Any other status = refused or no space.

- **Single-slot form:** sent before uploading an image, text or GIF to slot N. Example: `07 00 08 80 01 00 03`. The app waits for status 1 and only then starts the upload.
- **List form:** sent after a playlist is uploaded. It makes the device cycle through those slots. Example (slots 1, 2, 3): `09 00 08 80 03 00 01 02 03`.

This is the "switch program" command. To show a stored slot, send the single-slot form. This is how the app's channel list behaves, but the effect on the display was not observed (uncertain).

### 4.9 Remote-control program select (business / "devil eyes" remotes)

`ui/control/BusinessRemoteControlActivity.java:332`, `ui/control/DevilsEyeControActivity.java:515`

```
06 00 07 80 <n> <lang>
```

- `n` = item position + 1. This selects the n-th preset loaded through the remote screen.
- `lang` = 1 if the app language contains "zh", else 0.

### 4.10 Text scroll speed (live)

`SendCore.setTextSpeed`, SendCore.java:1057

```
05 00 03 01 <speed>
```

### 4.11 Exit current mode

`SendCore.sendExitCmd`, SendCore.java:1068

```
04 00 01 01
```

### 4.12 DIY mode control

`BaseSend.setDiyFunMode`, BaseSend.java:464

```
05 00 04 01 <mode>
```

`mode` values come from `ui/diy/DiyImageFun`, confirmed in smali `<clinit>`:

| mode | Name |
|---|---|
| 0 | QUIT_NOSAVE_KEEP_PREV |
| 1 | ENTER_CLEAR_CUR_SHOW |
| 2 | QUIT_STILL_CUR_SHOW |
| 3 | ENTER_NO_CLEAR_CUR_SHOW |

To draw: send mode 1 (or 3), then send DIY pixel frames (4.13), then mode 2 to keep the drawing or 0 to discard it.

### 4.13 DIY pixel drawing

`SendCore.sendDiyImageData`, SendCore.java:986. Legacy `payload()` with type 5.

| Byte | Value |
|---|---|
| 0-1 | len LE16 = 5 + n |
| 2-3 | `05 01` |
| 4 | moveType |
| 5… | n data bytes |

`moveType` comes from `ui/diy/DiyImageMoveType`:

| moveType | Name |
|---|---|
| 0 | NO_EFFECT |
| 1 | HORIZONTAL_MIRROR |
| 2 | VERTICAL_MIRROR |
| 3 | OVERALL_MOVEMENT |
| 4 | ERASE |

The data takes one of three forms:

- **Single pixel:** `R G B x y` (5 bytes). `x` = column, `y` = row, 0-based.
- **Multiple pixels, same colour:** `R G B x1 y1 x2 y2 …`. The app uses this for fills and erasing (colour `00 00 00`).
- **moveType 3:** the data is the raw `arrMoveDirectionNum` array (a shift direction and amount). Its exact layout was not traced (uncertain).

Coordinates are single bytes, so panels wider than 255 px cannot be addressed past x = 255.

Example (red pixel at 3,5): `0A 00 05 01 00 FF 00 00 03 05`.

### 4.14 Full-frame DIY refresh (undo/redo)

`SendCore.sendUnRedoImageData`, SendCore.java:581. Legacy `payload()` with type 6. Sent as a single frame with no ack loop.

| Byte | Value |
|---|---|
| 0-1 | len LE16 = 9 + n |
| 2-3 | `00 00` |
| 4 | `00` |
| 5-8 | `AppConfig.ledFrameSize` LE32 (4096 or 12288). The code writes the frame size, not n. |
| 9… | RGB888 frame, W×H×3 bytes |

### 4.15 Music rhythm

`BaseSend.sendRhythm`, BaseSend.java:154

```
06 00 00 02 <level> <mode>
```

`level` is about 0-7 (microphone volume scaled to 7). `mode` is the visual style.

`BaseSend.sendRhythmChart`, BaseSend.java:165:

```
10 00 01 02 <mode> b0 … b10
```

There are exactly 11 band bytes. For each input byte `v` (0-255): `q = v*15/255` (integer division). Then `b = q` if 1 ≤ q ≤ 15, otherwise `b = 1`. So 0 is sent as 1. Bands beyond the input length are 0. More than 11 inputs would overflow the app's array, so send at most 11.

### 4.16 Sport / speed display

`BaseSend.sendSportData`, BaseSend.java:383

```
07 00 06 00 <mode> <speed> <decimal>
```

---

## 5. Payload uploads (programs stored in slots)

### 5.1 Upload frame (`payloadChannel`)

`SendCore.payloadChannel`, SendCore.java:257. The jadx output is incomplete, but the smali in `dex/classes3.txt` (~274362) confirms that the chunk data is appended for types 2, 3, 4 and 7.

`totalData` is the complete payload (image file, GIF file, text blob). It is cut into chunks of `ledFrameSize` bytes (4096 or 12288; `min(ledFrameSize, totalData.len)`). The last chunk may be shorter. Each chunk is sent as one frame:

| Offset | Size | Field |
|---|---|---|
| 0 | 2 | len LE16 = chunk.len + 15 |
| 2 | 2 | dataType (table below) |
| 4 | 1 | option: `00` for the first chunk, `02` for every following chunk |
| 5 | 4 | totalData.len LE32 (same in every chunk) |
| 9 | 4 | CRC32(totalData) LE32 (same in every chunk) |
| 13 | 1 | sub: `00` for image and text, `02` for GIF and template |
| 14 | 1 | slot (1-based program number), or `65` (101), see below |
| 15 | chunk.len | chunk bytes |

| App type | dataType bytes | Content |
|---|---|---|
| 2 | `02 00` | still image |
| 3 | `03 00` | GIF animation |
| 4 | `00 01` | text |
| 7 | `04 00` | template / subzone (5.6) |
| 0, 6 | `00 00` | camera / raw frame (legacy header, 4.14 and 5.7) |
| 5 | `05 01` | DIY (legacy header, 4.13) |

Slot byte rules:

- On the first chunk the app uses one of:
  - the explicit slot passed by the playlist screens (last byte of `head`/`serial`);
  - the bulk-send index;
  - `ChannelIndex.inc()`: the lowest free slot starting at 1.
- Continuation chunks repeat the same slot.
- If the upload is "preview only" (`isDown == false`), byte 14 is overwritten with `0x65` in every chunk. This is the gallery's "send now" path. It probably means "display without storing" (uncertain).

A desktop client should pick the slot itself. Then:

1. On mcu > 4 devices, send 4.8 single-slot and wait for `05 00 08 80 01`.
2. Send the chunks.
3. Send 4.8 with the slot list.

### 5.2 Upload flow and timing

`SendCore.sendDataInner`, SendCore.java:2111, callback `ipixels/core/SendCore$sendDataInner$sendDataCallback$1.java`.

1. Send chunk 0 (option 00).
2. Wait for a notification that is one of the `sendDataInnerArrAnswer` entries (2.4):
   - last byte `01`: send the next chunk (option 02);
   - last byte `03`: the transfer is complete;
   - `05 00 00 00 02` (status 2): no space, abort;
   - status 0: CRC or command error, abort.
3. Timeouts:
   - First chunk: re-sent every 3 s, up to 3 attempts (`Observable.interval(3 s).take(3)`). The transfer fails with error 10013 at the third tick, after about 9 s.
   - Later chunks: the same pattern with a 2 s interval.

Ack opcodes seen for each type: image `02 00`, GIF `03 00`, text `00 01`, template `04 00`. The device appears to ack with the dataType of the upload. The single-chunk case can go straight to status `03`.

Variants:

| Method | File:line | Difference |
|---|---|---|
| `sendDataInner2` | SendCore.java:1157 | identical, sent to device 2 |
| `sendChannelImageData` / `sendChannelImageData2` | 606 / 832 | type 2. One 8 s timeout per chunk, no resend. `is_down` and `serial` (slot) come from the caller. |
| `sendGifData` | 1079 | `sendDataInner(type 3, head = empty)` |
| `sendChannelGifData` (1, 2) | 1101 | type 3 with an explicit slot and `isDown == false` |
| `sendTextDataInvokFun` (2) | 1023 | type 4, text blob (5.4) |
| `sendEyeData` | 2358 | type 3, two GIFs (left eye on device 1, right eye on device 2). After both finish, `sendSynchronization` (2938) re-sends the first 15 bytes of each first frame, with `len` patched to `0F 00`, as a "start together" trigger. |
| `sendDataTemInner` / `sendDataTemInner2` | 3986 / 4405 | template upload (5.6) |

### 5.3 Image payload

Source: `ui/gallery/LoadFragment$onCreateView$4$item$1.java`, `ipixels/utils/BGRUtils.java`.

`totalData` is either:

- **Raw RGB888**, row-major from the top-left, 3 bytes per pixel in the order R, G, B (`BGRUtils.bitmap2RGB`). Size W×H×3 for the panel in 3.4. The app uses raw RGB when the encoded file would be larger than W×H×3, or when ledType is 16 or 28.
- Otherwise **the encoded image file bytes** (PNG or JPEG as stored), already scaled to the panel size. The device decodes them itself. Which formats the firmware accepts is uncertain; the app sends whatever it scaled and saved.

There is no separate format flag in the frame. The device must tell raw from encoded by the length or the file magic (uncertain).

Worked example: a 2×1 image (red, blue), slot 1, first and only chunk.

- totalData = `FF 00 00 00 00 FF` (6 bytes)
- CRC32 = `0x7804E5E2`, on the wire `E2 E5 04 78`

```
15 00  02 00  00  06 00 00 00  E2 E5 04 78  00  01  FF 00 00 00 00 FF
```

`len = 6 + 15 = 21 = 0x15`.

### 5.4 Text payload (type 4)

Sources: `ipixels/core/text/TextAgreement.java`, `.../text/process/NewCommonTextProcess.java`, `CommonTextProcess.java`, `TextEmojiBGRUtils.java`, `ui/text/TextActivity.java` ~1890-1966.

`totalData` = header + one block per character. The maximum total is 102400 bytes.

Header (14 bytes, or 17 for some panels):

| Offset | Field |
|---|---|
| 0-1 | number of character blocks, LE16. The app rewrites it with the count actually included. |
| 2 | horizontal align: 0 left, 1 center, 2 right |
| 3 | vertical align: 3 top, 4 center, 5 bottom |
| 4 | effect: 0 fixed, 1 scroll left, 2 scroll right, 3 up, 4 down, 5 blink, 6 breath, 7 snowflakes, 8 laser |
| 5 | speed (seekbar; app default 80; range unknown) |
| 6 | colour mode: 0 = white, 1 = solid colour in bytes 7-9, 2-9 = gradient preset number |
| 7-9 | text R, G, B |
| 10 | background flag: 0 if the background is black, else 1 (uncertain if other values exist) |
| 11-13 | background R, G, B |
| 14-16 | only for ledType 16-19 or ≥ 24: border type, border speed, border effect |

The glyph format depends on firmware. It uses the getHwInfo `mcuVersion`.

**New format** (`NewCommonTextProcess`). Used when mcuVersion is in 1412-1499, 1809-1899, 2100-2699 or 2800-5999.

```
80  R G B  w  h  bitmap
```

- `w`, `h`: glyph width and height in pixels.
- Bitmap: `h` rows. Each row is padded to a multiple of 8 pixels, 1 bit per pixel, 1 = lit. Rows go top to bottom.
- Within each byte, pixel 0 is **bit 0** (LSB first).
- Bitmap length = `h × ceil(w/8)`.

**Old format** (`CommonTextProcess`). Used for all other mcuVersions.

```
sizeType  R G B  bitmap
```

| sizeType | Glyph size (w×h) |
|---|---|
| 0 | 8×16 |
| 1 | 16×16 |
| 2 | 16×32 |
| 3 | 32×32 |
| 4 | 24×48 |
| 5 | 48×48 |
| 6 | 32×64 |
| 7 | 64×64 |

The bit packing is the same as the new format (assumed; the helper is shared, uncertain).

**Emoji block** (both formats):

```
code  len(LE24, 3 bytes)  JPEG bytes
```

`code` by glyph height: 8 for 16 px, 12 for 20, 11 for 24, 9 for 32, 10 for 64.

The text is rendered by the app with an Android font. The client renders glyphs itself; the device has no font for this path.

Example: one 8×16 'A' in red, new format, left/top aligned, fixed, speed 80, solid colour, black background.

```
01 00 00 03 00 50 01 FF 00 00 00 00 00 00
80 FF 00 00 08 10 <16 bytes, 1 per row>
```

### 5.5 GIF payload (type 3)

`totalData` = the raw `.gif` file bytes, already scaled to the panel size by the app (`ui/gallery/AnimFragment.java`). Framing follows 5.1: dataType `03 00`, sub byte `02`.

### 5.6 Template / subzone (type 7)

`SendCore.sendTemplateData` (2980), `sendTemplateData2` (3648), `sendDataTemInner` (3986), `payloadTemChannel` (383).

`totalData` is a sequence of zones. Each zone is a 16-byte header followed by its content:

| Offset | Field |
|---|---|
| 0-3 | content length LE32 |
| 4 | content kind: 0 empty, 3 text, else the image/GIF type |
| 5 | x |
| 6 | y |
| 7 | width (`compactToOneByte` if > 255) |
| 8 | height |
| 9-11 | item border type, speed, effect |
| 12-14 | zone border type, speed, effect (template 1) or 0 |
| 15 | 0 |

The template types set the geometry:

- type 1: two horizontal text halves;
- type 2: text plus image side by side;
- others were not traced.

Frames use `payloadTemChannel`, the same layout as 5.1 with dataType `04 00` and sub `02`. After building, `sendDataTemInner` overwrites **byte 13 with `fileNum`**, and byte 14 = slot (or 101 for preview). There is one 8 s timeout per chunk. Acks are the same as 5.2.

This path is only partly traced (uncertain).

### 5.7 Camera / live frame (type 0, legacy)

`SendCore.sendCameraData`, SendCore.java:452. Uses legacy `payload()` with no CRC. Chunks are 12288 bytes regardless of panel.

| Offset | Field |
|---|---|
| 0-1 | len LE16 = chunk.len + 9 |
| 2-3 | `00 00` |
| 4 | option: 00 first, 02 next |
| 5-8 | `AppConfig.ledFrameSize` LE32. This is the configured frame size, not the data length; the device probably ignores it (uncertain). |
| 9… | chunk of the RGB888 frame |

The next chunk is sent when any `sendDataInnerArrAnswer` entry arrives. There is no timeout.

---

## 6. Other features

### 6.1 Alarm (opcode `00 80`)

`SendCore.sendAlarmClockData` (4547), `payLoadAlarmClockData` (4863).

The image is chunked by ledFrameSize. Each frame:

| Offset | Field |
|---|---|
| 0-1 | len LE16 = chunk.len + 24 |
| 2-3 | `00 80` |
| 4 | alarm number |
| 5 | week mask / day (from AlarmClockData.week; bit layout not traced) |
| 6 | hour |
| 7 | minute |
| 8-9 | duration in seconds, LE16: 10, 30, 60, 300 or 900 |
| 10 | type |
| 11 | buzzer, 1/0 |
| 12 | option: 0 first chunk, 2 next (assumed, as in 5.1) |
| 13-16 | image length LE32 |
| 17-20 | CRC32(image) LE |
| 21-22 | `00 00` |
| 23 | alarm number + 120 (slot for the alarm image) |
| 24… | chunk |

Acks are `05 00 00 80 01` and `05 00 00 80 03`. The timeout is 8 s.

### 6.2 Timer / scheduled on-off (opcode `11 80`)

`SendCore.sendTimingData` (4774):

```
09 00 11 80 <buzzer 1/0> <num> <week> <hour> <min>
```

Any 5-byte notification completes it. The ack list contains `05 00 11 80 01` and `05 00 11 80 00`.

### 6.3 Countdown (opcode `0D 80`)

`SendCore.setCountDown` (4932):

```
07 00 0D 80 <flag> <min> <sec>
```

`flag` is start/stop or pause (values not traced).

### 6.4 Stopwatch (opcode `09 80`)

`SendCore.setSecondChronograph` (4943):

```
05 00 09 80 <flag>
```

### 6.5 Scoreboard (opcode `0A 80`)

`SendCore.setScoreboard` (4954):

```
08 00 0A 80 <s1 LE16> <s2 LE16>
```

Example (3 : 12): `08 00 0A 80 03 00 0C 00`.

### 6.6 Password (opcodes `04 02` / `05 02`)

`BaseSend.setPwd` (289) and `verifyPwd` (308).

Password length is 4 digits for CID/PID 0035/01 and 0001/130, else 6. The password string is split into 2-digit decimal pairs, each sent as one byte (e.g. "123456" → `0C 22 38`).

- **Set:** `08 00 04 02 <flag> p1 p2 p3`
  - flag 1 = enable/set, 0 = disable (`ui/settings/SetPwdActivity` 521-543);
  - `p3 = 00` for 4-digit passwords;
  - reply `05 00 04 02 <status>`.
- **Verify:** `07 00 05 02 p1 p2 p3`
  - reply `05 00 05 02 01` = correct; any other status = wrong.

### 6.7 Eyes (dual screen)

See `sendEyeData` in 5.2. It uses type 3 GIF uploads to two devices and a 15-byte synchronization frame. The remote uses 4.9.

### 6.8 OTA (not needed for display use)

- `updateOtaMcuOrWifiStep1` (BaseSend.java:361): `0D 00 <otaType> C0 <pkgCount> <crc32 LE32> <binSize LE32>`. Acks are `05 00 00 C0 01` and `05 00 02 C0 01`. Data follows in 12288-byte packages (`utils/OTAHandler.java`).
- `upDataOTA2900Start` (379): `05 00 AA 55 02`.
- JieLi devices use the separate AE00 service (2.1).

---

## 7. Open questions

1. The UUID of the notify characteristic. It is probably `FA03`; confirm with a GATT dump.
2. Bytes 5-9 of the getLedType response.
3. Seekbar ranges: text speed, brightness (0-100?), rhythm level.
4. Which image encodings the firmware decodes when not sent as raw RGB (PNG? JPEG? both?). How the device distinguishes them from raw RGB.
5. Exact meaning of slot value `0x65` (preview without saving?).
6. Orientation values 2 and 3.
7. Layout of `arrMoveDirectionNum` for DIY moveType 3.
8. The alarm week byte layout, and the countdown and stopwatch flag values.
9. Maximum number of slots, and whether 4.8 single-slot also switches the display immediately.
10. Template (type 7) zone geometry for template types other than 1 and 2.
11. Trigger condition for `getLedTypeMecha`.
