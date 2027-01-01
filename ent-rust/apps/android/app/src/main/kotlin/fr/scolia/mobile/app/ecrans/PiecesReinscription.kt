package fr.scolia.mobile.app.ecrans

import android.Manifest
import android.content.pm.PackageManager
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.core.DepotFichiers
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.PieceADeposer
import fr.scolia.mobile.core.Reinscription
import fr.scolia.mobile.core.deposerPieceReinscription
import fr.scolia.mobile.core.piecesReinscription
import java.io.File
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * Pièces d'une réinscription : la famille photographie chaque page (ou choisit une image, ou un PDF) puis envoie.
 * Les pages sont redressées, réduites et débarrassées de leurs métadonnées sur l'appareil ; rien n'est gardé hors ligne.
 */
@Composable
fun PiecesDossier(modele: AppModele, dossierId: String) {
    val client = modele.client!!
    var version by remember(dossierId) { mutableIntStateOf(0) }
    Chargeur("reinscription-pieces:$dossierId:$version", modele::sessionPerdue, { Lecture(client.piecesReinscription(dossierId), false, System.currentTimeMillis()) }) { pieces, _ ->
        if (pieces.isNotEmpty()) {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("Pièces demandées", style = MaterialTheme.typography.titleSmall)
                pieces.forEach { p ->
                    LignePiece(modele, dossierId, p, { code, corps, cle -> client.deposerPieceReinscription(dossierId, code, corps, cle) }) { version++ }
                }
            }
        }
    }
}

@Composable
internal fun LignePiece(
    modele: AppModele,
    dossierId: String,
    piece: PieceADeposer,
    deposer: suspend (String, DepotFichiers, String) -> Unit,
    envoyee: () -> Unit,
) {
    val contexte = LocalContext.current
    val portee = rememberCoroutineScope()
    var pages by remember(piece.code) { mutableStateOf<List<ByteArray>>(emptyList()) }
    var message by remember(piece.code) { mutableStateOf<String?>(null) }
    var envoi by remember(piece.code) { mutableStateOf(false) }
    val dossier = remember { File(contexte.cacheDir, "pieces").apply { mkdirs() } }
    val cible = remember(piece.code) { File(dossier, "prise-${piece.code.filter(Char::isLetterOrDigit)}.jpg") }

    fun envoyer(liste: List<ByteArray>) {
        val corps = Reinscription.corpsDepot(liste)
        if (corps == null) {
            message = Reinscription.erreurPages(liste)
            return
        }
        envoi = true
        message = null
        portee.launch {
            message = action(modele) {
                modele.cles.executer("reinscription-piece:$dossierId:${piece.code}:${liste.sumOf { it.size }}:${liste.last().contentHashCode()}") { cle ->
                    deposer(piece.code, corps, cle)
                }
                pages = emptyList()
                envoyee()
                "Pièce envoyée. L'établissement va la vérifier."
            }
            envoi = false
        }
    }

    fun ajouter(fichier: () -> File?) {
        envoi = true
        message = null
        portee.launch {
            val octets = withContext(Dispatchers.IO) {
                var lu: File? = null
                try {
                    lu = fichier()
                    lu?.let { preparerImage(it) }
                } catch (e: IOException) {
                    null
                } catch (e: SecurityException) {
                    null
                } finally {
                    lu?.delete()
                }
            }
            if (octets == null) message = "Image illisible." else pages = pages + octets
            envoi = false
        }
    }

    fun lire(uri: Uri): ByteArray? = try {
        contexte.contentResolver.openInputStream(uri)?.use { it.readNBytesBornes(Reinscription.OCTETS_MAX + 1) }
    } catch (e: IOException) {
        null
    } catch (e: SecurityException) {
        null
    }

    val prise = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { ok -> if (ok) ajouter { cible } else cible.delete() }
    val choix = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri: Uri? ->
        if (uri != null) {
            ajouter {
                File(dossier, "choisie").also { copie ->
                    contexte.contentResolver.openInputStream(uri)?.use { entree -> copie.outputStream().use { entree.copyTo(it) } }
                }
            }
        }
    }
    val pdf = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri: Uri? ->
        if (uri != null) {
            portee.launch {
                val octets = withContext(Dispatchers.IO) { lire(uri) }
                if (octets == null) message = "Fichier illisible." else envoyer(listOf(octets))
            }
        }
    }
    fun photographier() = prise.launch(FileProvider.getUriForFile(contexte, "${contexte.packageName}.fichiers", cible))
    val permission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { accordee ->
        if (accordee) photographier() else message = "Autorisez la caméra, ou choisissez une image existante."
    }

    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(piece.libelle)
        Text(Reinscription.etatPiece(piece), style = MaterialTheme.typography.bodySmall)
        piece.consigne?.takeIf { it.isNotBlank() }?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
        if (Reinscription.aDeposer(piece)) {
            OutlinedButton(
                enabled = !envoi && pages.size < Reinscription.PAGES_MAX,
                modifier = Modifier.heightIn(min = 48.dp).testTag("piece-photo-${piece.code}"),
                onClick = {
                    if (ContextCompat.checkSelfPermission(contexte, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) photographier()
                    else permission.launch(Manifest.permission.CAMERA)
                },
            ) { Text(if (pages.isEmpty()) "Photographier" else "Ajouter une page") }
            if (pages.isEmpty()) {
                TextButton(enabled = !envoi, onClick = { choix.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) }) { Text("Choisir une image") }
                TextButton(enabled = !envoi, onClick = { pdf.launch(arrayOf("application/pdf")) }) { Text("Choisir un PDF") }
            } else {
                Text(if (pages.size == 1) "1 page prête" else "${pages.size} pages prêtes")
                Button(
                    enabled = !envoi,
                    modifier = Modifier.heightIn(min = 48.dp).testTag("piece-envoyer-${piece.code}"),
                    onClick = { envoyer(pages) },
                ) { Text(if (envoi) "Envoi…" else "Envoyer") }
                TextButton(enabled = !envoi, onClick = { pages = emptyList(); message = null }) { Text("Recommencer") }
            }
        }
        message?.let { Text(it, modifier = Modifier.testTag("piece-message-${piece.code}")) }
    }
}

/** Lit au plus [max] octets (`InputStream.readNBytes` n'existe pas avant Android 13). */
private fun java.io.InputStream.readNBytesBornes(max: Int): ByteArray {
    val sortie = java.io.ByteArrayOutputStream()
    val tampon = ByteArray(64 * 1024)
    while (sortie.size() < max) {
        val n = read(tampon, 0, minOf(tampon.size, max - sortie.size()))
        if (n < 0) break
        sortie.write(tampon, 0, n)
    }
    return sortie.toByteArray()
}
