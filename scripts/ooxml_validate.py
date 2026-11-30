"""Check an exported .xlsx against the ECMA-376 transitional XML schemas.

    python3 scripts/ooxml_validate.py out.xlsx

Stricter than reading the file back: element order, attribute names and types.
It does not check formula text (Excel's other common reason for "We found a
problem with some content"); tests/xlsx_export.rs covers that. The schemas are
downloaded once (python-docx keeps a copy) into ~/.cache/ledger-ooxml-xsd.
Word output from docx-rs does not pass these schemas (element order inside
pPr/rPr) although Word opens it, so only .xlsx is checked by default.
"""
import os, sys, urllib.request, zipfile
from lxml import etree

BASE = "https://raw.githubusercontent.com/python-openxml/python-docx/master/ref/xsd/"
FILES = ["sml.xsd", "dml-chart.xsd", "dml-main.xsd", "dml-spreadsheetDrawing.xsd", "dml-chartDrawing.xsd",
         "dml-diagram.xsd", "dml-picture.xsd", "dml-lockedCanvas.xsd", "dml-wordprocessingDrawing.xsd",
         "shared-commonSimpleTypes.xsd", "shared-relationshipReference.xsd", "shared-math.xsd",
         "shared-customXmlSchemaProperties.xsd", "shared-documentPropertiesVariantTypes.xsd", "wml.xsd",
         "vml-main.xsd", "vml-officeDrawing.xsd", "vml-wordprocessingDrawing.xsd", "vml-spreadsheetDrawing.xsd",
         "vml-presentationDrawing.xsd"]
XML_XSD = """<?xml version="1.0"?><xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema"
 targetNamespace="http://www.w3.org/XML/1998/namespace"><xs:attribute name="space" type="xs:NCName"/>
 <xs:attribute name="lang" type="xs:language"/></xs:schema>"""
SCHEMA = {
    "http://schemas.openxmlformats.org/spreadsheetml/2006/main": "sml.xsd",
    "http://schemas.openxmlformats.org/drawingml/2006/chart": "dml-chart.xsd",
    "http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing": "dml-spreadsheetDrawing.xsd",
    "http://schemas.openxmlformats.org/drawingml/2006/main": "dml-main.xsd",
}
DIR = os.path.expanduser("~/.cache/ledger-ooxml-xsd")


def fetch():
    os.makedirs(DIR, exist_ok=True)
    for f in FILES:
        p = os.path.join(DIR, f)
        if not os.path.exists(p):
            urllib.request.urlretrieve(BASE + f, p)
    p = os.path.join(DIR, "xml.xsd")
    if not os.path.exists(p):
        open(p, "w").write(XML_XSD)
    for f in ("wml.xsd", "shared-math.xsd"):
        p = os.path.join(DIR, f)
        s = open(p).read().replace('namespace="http://www.w3.org/XML/1998/namespace"/>',
                                    'namespace="http://www.w3.org/XML/1998/namespace" schemaLocation="xml.xsd"/>')
        open(p, "w").write(s)


def main(paths):
    fetch()
    cache, bad = {}, 0
    for path in paths:
        z = zipfile.ZipFile(path)
        for name in z.namelist():
            if not name.endswith(".xml"):
                continue
            root = etree.fromstring(z.read(name))
            # Excel itself writes xml:space="preserve" on <t>, which the schema leaves out.
            for el in root.iter():
                el.attrib.pop("{http://www.w3.org/XML/1998/namespace}space", None)
            f = SCHEMA.get(etree.QName(root).namespace)
            if not f:
                continue
            if f not in cache:
                cache[f] = etree.XMLSchema(etree.parse(os.path.join(DIR, f)))
            if not cache[f].validate(root):
                bad += 1
                for e in list(cache[f].error_log)[:5]:
                    print(f"{path}: {name}: {e.message}")
    print("ok" if not bad else f"{bad} part(s) failed")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
