package fr.scolia.mobile.core

/** ET13 (ETR-279) : plusieurs photos → un seul PDF, une page par photo. Les JPEG sont repris tels quels. */
object PdfPhotos {
    const val MAX = 20

    /** `largeur` et `hauteur` en pixels ; l'image est en couleurs (3 composantes). */
    class Photo(val jpeg: ByteArray, val largeur: Int, val hauteur: Int)

    fun nom(horodatage: String) = "Photos $horodatage.pdf"

    fun assembler(photos: List<Photo>): ByteArray {
        require(photos.isNotEmpty()) { "Aucune photo." }
        val sortie = java.io.ByteArrayOutputStream()
        val positions = mutableListOf<Int>()
        fun ecrire(s: String) = sortie.write(s.toByteArray(Charsets.ISO_8859_1))
        fun objet(dico: String, flux: ByteArray? = null) {
            positions += sortie.size()
            ecrire("${positions.size} 0 obj\n$dico\n")
            flux?.let { ecrire("stream\n"); sortie.write(it); ecrire("\nendstream\n") }
            ecrire("endobj\n")
        }
        ecrire("%PDF-1.4\n")
        // Objets : 1 catalogue, 2 arbre des pages, puis trois par photo (page, image, contenu).
        objet("<< /Type /Catalog /Pages 2 0 R >>")
        val pages = photos.indices.joinToString(" ") { "${3 + 3 * it} 0 R" }
        objet("<< /Type /Pages /Count ${photos.size} /Kids [$pages] >>")
        photos.forEachIndexed { i, p ->
            val n = 3 + 3 * i
            // Largeur d'une page A4 (595 points), hauteur selon la photo.
            val h = maxOf(1, 595 * p.hauteur / maxOf(1, p.largeur))
            objet("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 $h] /Resources << /XObject << /P ${n + 1} 0 R >> >> /Contents ${n + 2} 0 R >>")
            objet("<< /Type /XObject /Subtype /Image /Width ${p.largeur} /Height ${p.hauteur} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length ${p.jpeg.size} >>", p.jpeg)
            val dessin = "q 595 0 0 $h 0 0 cm /P Do Q".toByteArray(Charsets.ISO_8859_1)
            objet("<< /Length ${dessin.size} >>", dessin)
        }
        val table = sortie.size()
        ecrire("xref\n0 ${positions.size + 1}\n0000000000 65535 f \n")
        positions.forEach { ecrire("${it.toString().padStart(10, '0')} 00000 n \n") }
        ecrire("trailer\n<< /Size ${positions.size + 1} /Root 1 0 R >>\nstartxref\n$table\n%%EOF\n")
        return sortie.toByteArray()
    }
}
