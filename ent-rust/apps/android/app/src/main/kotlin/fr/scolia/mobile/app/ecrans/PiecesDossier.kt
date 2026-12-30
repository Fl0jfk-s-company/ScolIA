package fr.scolia.mobile.app.ecrans

import android.Manifest
import android.content.pm.PackageManager
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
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
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.PieceDossier
import fr.scolia.mobile.core.PiecesDossier
import fr.scolia.mobile.core.PiecesDossierSujet
import fr.scolia.mobile.core.deposerPieceDossier
import fr.scolia.mobile.core.mesPiecesDossier
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File

/** Pièces demandées à la famille (socle 7, lot D5). Sans demande, rien ne s'affiche. */
@Composable
fun SectionPiecesDossier(modele: AppModele) {
    var sujets by remember { mutableStateOf<List<PiecesDossierSujet>>(emptyList()) }
    var version by remember { mutableIntStateOf(0) }
    LaunchedEffect(version) {
        try {
            sujets = modele.client!!.mesPiecesDossier()
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
        } catch (e: ErreurApi) {
            sujets = emptyList()
        }
    }
    sujets.forEach { sujet ->
        Text(
            if (sujet.prenom.isBlank()) "Pièces demandées" else "Pièces demandées pour ${sujet.prenom}",
            style = MaterialTheme.typography.titleMedium,
        )
        sujet.lignes.forEach { piece -> CartePieceDossier(modele, piece) { version++ } }
    }
}

@Composable
private fun CartePieceDossier(modele: AppModele, piece: PieceDossier, deposee: () -> Unit) {
    val contexte = LocalContext.current
    val portee = rememberCoroutineScope()
    var photos by remember(piece.demandeId) { mutableStateOf<List<ByteArray>>(emptyList()) }
    var envoi by remember(piece.demandeId) { mutableStateOf(false) }
    var message by remember(piece.demandeId) { mutableStateOf<String?>(null) }
    val dossier = remember { File(contexte.cacheDir, "pieces").apply { mkdirs() } }
    val cible = remember(piece.demandeId) { File(dossier, "prise-${piece.demandeId}.jpg") }

    fun ajouter(source: () -> File?) {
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
            if (octets == null) message = "Image illisible." else photos = photos + octets
            envoi = false
        }
    }

    val prise = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { ok -> if (ok) ajouter { cible } else cible.delete() }
    val choix = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri: Uri? ->
        if (uri != null) {
            ajouter {
                File(dossier, "choisie-${piece.demandeId}").also { copie ->
                    contexte.contentResolver.openInputStream(uri)?.use { entree -> copie.outputStream().use { entree.copyTo(it) } }
                }
            }
        }
    }
    fun photographier() = prise.launch(FileProvider.getUriForFile(contexte, "${contexte.packageName}.fichiers", cible))
    val permission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { accordee ->
        if (accordee) photographier() else message = "Autorisez la caméra, ou choisissez une image existante."
    }

    Card(Modifier.fillMaxWidth().testTag("piece-demandee-${piece.demandeId}")) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(piece.libelle, style = MaterialTheme.typography.titleMedium)
            Text(listOfNotNull(PiecesDossier.etat(piece), PiecesDossier.echeance(piece)).joinToString(" · "), color = MaterialTheme.colorScheme.onSurfaceVariant)
            if (piece.motif.isNotBlank()) Text(piece.motif, style = MaterialTheme.typography.bodySmall)
            if (piece.conseil.isNotBlank()) Text(piece.conseil, style = MaterialTheme.typography.bodySmall)
            if (PiecesDossier.aDeposer(piece)) {
                OutlinedButton(
                    enabled = !envoi,
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
                    onClick = {
                        if (ContextCompat.checkSelfPermission(contexte, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) {
                            photographier()
                        } else {
                            permission.launch(Manifest.permission.CAMERA)
                        }
                    },
                ) { Text("Prendre en photo") }
                OutlinedButton(
                    enabled = !envoi,
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
                    onClick = { choix.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) },
                ) { Text("Choisir une image") }
                if (photos.isNotEmpty()) {
                    Button(
                        enabled = !envoi,
                        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("piece-envoyer-${piece.demandeId}"),
                        onClick = {
                            val corps = PiecesDossier.corps(photos)
                            if (corps == null) {
                                message = "Envoi trop lourd ou trop de pages."
                                return@Button
                            }
                            envoi = true
                            portee.launch {
                                try {
                                    modele.cles.executer(PiecesDossier.intention(piece.demandeId, corps)) { k ->
                                        modele.client!!.deposerPieceDossier(piece.demandeId, corps, k)
                                    }
                                    photos = emptyList()
                                    message = PiecesDossier.MESSAGE_DEPOSEE
                                    deposee()
                                } catch (e: ErreurApi.NonAuthentifie) {
                                    modele.sessionPerdue()
                                } catch (e: ErreurApi.AppliTropAncienne) {
                                    MiseAJour.exiger(e.message)
                                } catch (e: kotlinx.coroutines.CancellationException) {
                                    throw e
                                } catch (e: Exception) {
                                    message = e.message ?: "La pièce n'a pas été envoyée."
                                }
                                envoi = false
                            }
                        },
                    ) { Text(if (photos.size > 1) "Envoyer ${photos.size} pages" else "Envoyer la page") }
                    TextButton(enabled = !envoi, onClick = { photos = emptyList() }) { Text("Retirer les photos") }
                }
            }
            message?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
        }
    }
}
