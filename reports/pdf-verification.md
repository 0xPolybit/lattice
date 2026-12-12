# PDF verification record

**Artifact:** `docs/ontologies-and-lattice.pdf`  
**Verified:** 2026-12-10, by Kimi K3.1 Pro in the main thread  
**SHA-256:** `E3BFB5C17703A67E214F3B0D00CF72B588D5303C312F659E10F1503ECBEA1A74`

## Final artifact

- Pages: **10**
- File size: **91,509 bytes**
- Extracted text: **12,336 characters**
- Metadata title: `Ontologies, in plain language - and what Lattice does`
- Editable source: `reports/ontologies-and-lattice.md`
- Reproducible builder: `reports/build_ontologies_pdf.py`

Codex GPT 6 Luna produced the editable guide and initial builder. Kimi corrected pagination and metadata, built the PDF with ReportLab in an isolated repository-local Python environment, and performed the checks below.

## Checks performed

- Rebuilt the PDF from the editable source.
- Reopened it with pypdf and confirmed page count, file size and metadata.
- Confirmed all 14 numbered sections are present.
- Confirmed required comparison-system and W3C URLs are present.
- Confirmed no blank pages and no Unicode replacement glyphs in extracted text.
- Used pdfplumber to confirm every extracted character lies within its page bounds.
- Rendered all 10 pages to PNG with Poppler and inspected the page images and contact sheet for clipping, overlap, missing glyphs, table overflow and blank pages.
- Ran `git diff --check` successfully.

The first build was only five dense pages and had a garbled metadata dash. It was corrected to ten pages with an ASCII metadata hyphen and rebuilt before these final checks.

## Remaining limitations

The PDF is a beginner guide, not an independent evaluation of third-party systems. Their benchmark results were not reproduced. Visual inspection used rendered page images and a contact sheet; the temporary environment, package cache and review images were removed after verification.
