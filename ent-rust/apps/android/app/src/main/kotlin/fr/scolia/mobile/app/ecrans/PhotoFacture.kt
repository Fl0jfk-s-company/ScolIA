package fr.scolia.mobile.app.ecrans

import android.Manifest
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.media.ExifInterface
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.Button
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.DeposerPieceMobileBody
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.PhotoFacture
import fr.scolia.mobile.core.deposerPieceFacture
import java.io.ByteArrayOutputStream
import java.io.File
import java.time.LocalDateTime
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Déclaration de l'écran « Photo de facture » (une ligne dans [RegistreEcrans]). */
val ecranPhotoFacture = EcranDeclare(PhotoFacture.MODULE) { m, _, _ -> EcranPhotoFacture(m) }

// Photo de facture (socle 48, CG-M1, lot CG20) : prendre ou choisir une image et la déposer. Elle est redressée, réduite et
// réencodée sur l'appareil (sans métadonnées), le fichier temporaire est effacé aussitôt lu, rien n'est gardé hors ligne.
// Le serveur décide de tout ; la lecture et la validation restent sur le web.

/** Redresse, réduit et réencode en JPEG ; `null` si l'image est illisible. */
internal fun preparerImage(fichier: File): ByteArray? {
    val bornes = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeFile(fichier.path, bornes)
    if (bornes.outWidth <= 0 || bornes.outHeight <= 0) return null
    val options = BitmapFactory.Options().apply { inSampleSize = PhotoFacture.echantillon(bornes.outWidth, bornes.outHeight) }
    val brute = BitmapFactory.decodeFile(fichier.path, options) ?: return null
    val angle = when (ExifInterface(fichier.path).getAttributeInt(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL)) {
        ExifInterface.ORIENTATION_ROTATE_90 -> 90f
        ExifInterface.ORIENTATION_ROTATE_180 -> 180f
        ExifInterface.ORIENTATION_ROTATE_270 -> 270f
        else -> 0f
    }
    val echelle = minOf(1f, PhotoFacture.COTE_MAX.toFloat() / maxOf(brute.width, brute.height))
    val image = Bitmap.createBitmap(brute, 0, 0, brute.width, brute.height, Matrix().apply { postScale(echelle, echelle); postRotate(angle) }, true)
    return ByteArrayOutputStream().also { image.compress(Bitmap.CompressFormat.JPEG, 85, it) }.toByteArray()
}

@Composable
fun EcranPhotoFacture(modele: AppModele) {
    val contexte = LocalContext.current
    val portee = rememberCoroutineScope()
    var type by rememberSaveable { mutableStateOf("facture") }
    var message by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var photo by remember { mutableStateOf<DeposerPieceMobileBody?>(null) }
    val dossier = remember { File(contexte.cacheDir, "factures").apply { mkdirs() } }
    val cible = remember { File(dossier, "prise.jpg") }

    fun retenir(source: suspend () -> File?) {
        envoi = true
        message = null
        portee.launch {
            val octets = withContext(Dispatchers.IO) {
                var fichier: File? = null
                try {
                    fichier = source()
                    fichier?.let { preparerImage(it) }
                } catch (e: java.io.IOException) {
                    null
                } catch (e: SecurityException) {
                    null
                } finally {
                    fichier?.delete()
                }
            }
            val nom = PhotoFacture.nom(LocalDateTime.now(ZoneId.of("Europe/Paris")).format(DateTimeFormatter.ofPattern("yyyyMMdd-HHmmss")))
            photo = octets?.let { PhotoFacture.corps(nom, it, type) }
            if (photo == null) message = "Image illisible ou trop lourde."
            envoi = false
        }
    }

    val prise = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { ok -> if (ok) retenir { cible } else cible.delete() }
    val choix = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri: Uri? ->
        if (uri != null) {
            retenir {
                File(dossier, "choisie").also { copie ->
                    contexte.contentResolver.openInputStream(uri)?.use { entree -> copie.outputStream().use { entree.copyTo(it) } }
                }
            }
        }
    }
    fun photographier() = prise.launch(FileProvider.getUriForFile(contexte, "${contexte.packageName}.fichiers", cible))
    val permission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { accordee ->
        if (accordee) photographier() else message = "Autorisez la caméra, ou choisissez une image existante."
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Déposer une pièce comptable")
        PhotoFacture.TYPES.forEach { (code, libelle) ->
            FilterChip(selected = type == code, onClick = { type = code; photo = photo?.copy(typePiece = code) }, label = { Text(libelle) })
        }
        OutlinedButton(
            enabled = !envoi,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("facture-photographier"),
            onClick = {
                // La caméra est déclarée par l'appli (QR code) : Android exige alors l'autorisation avant l'appareil photo.
                if (ContextCompat.checkSelfPermission(contexte, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) {
                    photographier()
                } else {
                    permission.launch(Manifest.permission.CAMERA)
                }
            },
        ) { Text("Prendre en photo") }
        OutlinedButton(
            enabled = !envoi,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("facture-choisir"),
            onClick = { choix.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) },
        ) { Text("Choisir une image") }
        photo?.let { p ->
            Text("Image prête : ${p.nom}")
            Button(
                enabled = !envoi,
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("facture-envoyer"),
                onClick = {
                    envoi = true
                    portee.launch {
                        try {
                            val r = modele.cles.executer(PhotoFacture.intention(p)) { k -> modele.client!!.deposerPieceFacture(p, k) }
                            photo = null
                            message = PhotoFacture.message(r)
                        } catch (e: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (e: ErreurApi.AppliTropAncienne) {
                            MiseAJour.exiger(e.message)
                        } catch (e: kotlinx.coroutines.CancellationException) {
                            throw e
                        } catch (e: Exception) {
                            message = e.message ?: "La pièce n'a pas été déposée."
                        }
                        envoi = false
                    }
                },
            ) { Text("Envoyer") }
        }
        message?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
        Text("La lecture et la validation de la facture se font sur le web. Un ticket de note de frais se dépose dans « Notes de frais ».", style = MaterialTheme.typography.bodySmall)
    }
}
