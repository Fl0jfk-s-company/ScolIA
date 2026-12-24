package fr.scolia.mobile.app.ecrans

import android.content.ContentResolver
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.media.ExifInterface
import android.net.Uri
import fr.scolia.mobile.core.NotesFrais
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream

/** Un justificatif prêt à partir : octets, nom et extension. Jamais gardé : ni sur disque, ni dans un journal. */
class JustificatifPret(val octets: ByteArray, val nom: String)

/**
 * Prépare le fichier d'un ticket : une photo est redressée (orientation EXIF), réduite à [NotesFrais.COTE_MAX_PHOTO] pixels de grand
 * côté et recompressée en JPEG (la position GPS de l'appareil n'est donc pas envoyée) ; un PDF part tel quel. Tout autre type est
 * refusé ici (le serveur refuse de toute façon). Retourne `null` si le fichier est illisible ou trop lourd.
 */
object PhotoJustificatif {
    private const val LECTURE_MAX = 40 * 1024 * 1024

    fun preparer(resolveur: ContentResolver, uri: Uri, horodatage: String): JustificatifPret? {
        val brut = resolveur.openInputStream(uri)?.use { lireBorne(it) } ?: return null
        if (brut.isEmpty() || brut.size > LECTURE_MAX) return null
        return when {
            estPdf(brut) -> if (NotesFrais.envoyable(brut.size)) JustificatifPret(brut, NotesFrais.nomJustificatif(horodatage, "pdf")) else null
            estImage(brut) -> reduire(brut)?.takeIf { NotesFrais.envoyable(it.size) }?.let { JustificatifPret(it, NotesFrais.nomJustificatif(horodatage, "jpg")) }
            else -> null
        }
    }

    /** Lit au plus [LECTURE_MAX] + 1 octets (la taille excédentaire signale un fichier trop lourd). */
    private fun lireBorne(entree: java.io.InputStream): ByteArray {
        val sortie = ByteArrayOutputStream()
        val tampon = ByteArray(64 * 1024)
        while (sortie.size() <= LECTURE_MAX) {
            val n = entree.read(tampon, 0, minOf(tampon.size, LECTURE_MAX + 1 - sortie.size()))
            if (n < 0) break
            sortie.write(tampon, 0, n)
        }
        return sortie.toByteArray()
    }

    private fun estPdf(b: ByteArray) = b.size > 4 && b[0] == '%'.code.toByte() && b[1] == 'P'.code.toByte() && b[2] == 'D'.code.toByte() && b[3] == 'F'.code.toByte()

    private fun estImage(b: ByteArray): Boolean {
        val jpeg = b.size > 3 && b[0] == 0xFF.toByte() && b[1] == 0xD8.toByte()
        val png = b.size > 8 && b[0] == 0x89.toByte() && b[1] == 'P'.code.toByte() && b[2] == 'N'.code.toByte() && b[3] == 'G'.code.toByte()
        val webp = b.size > 12 && b[0] == 'R'.code.toByte() && b[1] == 'I'.code.toByte() && b[8] == 'W'.code.toByte() && b[9] == 'E'.code.toByte()
        return jpeg || png || webp
    }

    private fun reduire(brut: ByteArray): ByteArray? {
        val bornes = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(brut, 0, brut.size, bornes)
        if (bornes.outWidth <= 0 || bornes.outHeight <= 0) return null
        var echantillon = 1
        while (maxOf(bornes.outWidth, bornes.outHeight) / (echantillon * 2) >= NotesFrais.COTE_MAX_PHOTO) echantillon *= 2
        val lu = BitmapFactory.decodeByteArray(brut, 0, brut.size, BitmapFactory.Options().apply { inSampleSize = echantillon }) ?: return null
        val (l, h) = NotesFrais.dimensionsReduites(lu.width, lu.height)
        val redim = if (l == lu.width && h == lu.height) lu else Bitmap.createScaledBitmap(lu, l, h, true)
        val droit = pivoter(redim, orientation(brut))
        val sortie = ByteArrayOutputStream()
        if (!droit.compress(Bitmap.CompressFormat.JPEG, 82, sortie)) return null
        return sortie.toByteArray()
    }

    private fun orientation(brut: ByteArray): Int =
        try {
            ExifInterface(ByteArrayInputStream(brut)).getAttributeInt(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL)
        } catch (e: Exception) {
            ExifInterface.ORIENTATION_NORMAL
        }

    private fun pivoter(b: Bitmap, orientation: Int): Bitmap {
        val m = Matrix()
        when (orientation) {
            ExifInterface.ORIENTATION_ROTATE_90 -> m.postRotate(90f)
            ExifInterface.ORIENTATION_ROTATE_180 -> m.postRotate(180f)
            ExifInterface.ORIENTATION_ROTATE_270 -> m.postRotate(270f)
            else -> return b
        }
        return Bitmap.createBitmap(b, 0, 0, b.width, b.height, m, true)
    }
}
