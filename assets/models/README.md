# Reading models

These files are built into the `gradercraft` executable, so reading works offline.

| File | What it does | SHA-256 |
|------|--------------|---------|
| `PP-OCRv6_det_small.onnx` | Finds lines of text in a picture | `090f04abcd9d9a7498bc4ebf677e4cb9bdce1fe4197ddb7e529f1ef44e1ff94f` |
| `PP-OCRv6_rec_small.onnx` | Reads one line of text; holds its own list of characters | `6f327246b50388f3c176ae304bd95767ea6dc0c9ae92153ef8cbe210b3c14884` |

They are PaddleOCR's PP-OCRv6 small models (Copyright PaddlePaddle Authors),
converted to ONNX by RapidOCR and copied unchanged from its Python package
`rapidocr` 3.9.2. License: Apache-2.0, see `LICENSE`.
