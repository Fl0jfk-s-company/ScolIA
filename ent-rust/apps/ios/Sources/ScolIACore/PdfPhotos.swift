import Foundation

/// ET13 (ETR-279) : plusieurs photos → un seul PDF, une page par photo. Les JPEG sont repris tels quels.
public enum PdfPhotos {
    public static let max = 20

    /// `largeur` et `hauteur` en pixels ; l'image est en couleurs (3 composantes).
    public struct Photo {
        public let jpeg: Data
        public let largeur: Int
        public let hauteur: Int

        public init(jpeg: Data, largeur: Int, hauteur: Int) {
            self.jpeg = jpeg
            self.largeur = largeur
            self.hauteur = hauteur
        }
    }

    public static func nom(_ horodatage: String) -> String { "Photos \(horodatage).pdf" }

    public static func assembler(_ photos: [Photo]) -> Data {
        var sortie = Data()
        var positions: [Int] = []
        func ecrire(_ s: String) { sortie.append(s.data(using: .isoLatin1)!) }
        func objet(_ dico: String, _ flux: Data? = nil) {
            positions.append(sortie.count)
            ecrire("\(positions.count) 0 obj\n\(dico)\n")
            if let flux {
                ecrire("stream\n")
                sortie.append(flux)
                ecrire("\nendstream\n")
            }
            ecrire("endobj\n")
        }
        ecrire("%PDF-1.4\n")
        // Objets : 1 catalogue, 2 arbre des pages, puis trois par photo (page, image, contenu).
        objet("<< /Type /Catalog /Pages 2 0 R >>")
        let pages = photos.indices.map { "\(3 + 3 * $0) 0 R" }.joined(separator: " ")
        objet("<< /Type /Pages /Count \(photos.count) /Kids [\(pages)] >>")
        for (i, p) in photos.enumerated() {
            let n = 3 + 3 * i
            // Largeur d'une page A4 (595 points), hauteur selon la photo.
            let h = Swift.max(1, 595 * p.hauteur / Swift.max(1, p.largeur))
            objet("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 \(h)] /Resources << /XObject << /P \(n + 1) 0 R >> >> /Contents \(n + 2) 0 R >>")
            objet("<< /Type /XObject /Subtype /Image /Width \(p.largeur) /Height \(p.hauteur) /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length \(p.jpeg.count) >>", p.jpeg)
            let dessin = Data("q 595 0 0 \(h) 0 0 cm /P Do Q".utf8)
            objet("<< /Length \(dessin.count) >>", dessin)
        }
        let table = sortie.count
        ecrire("xref\n0 \(positions.count + 1)\n0000000000 65535 f \n")
        for p in positions { ecrire(String(format: "%010d 00000 n \n", p)) }
        ecrire("trailer\n<< /Size \(positions.count + 1) /Root 1 0 R >>\nstartxref\n\(table)\n%%EOF\n")
        return sortie
    }
}
