package fr.scolia.mobile.app.ecrans

import android.graphics.BitmapFactory
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.ClasseEcole
import fr.scolia.mobile.core.EcolePhotos
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.PhotoClasse
import fr.scolia.mobile.core.PhotoClasseSaisie
import fr.scolia.mobile.core.classeEcole
import fr.scolia.mobile.core.elevesPhotoClasse
import fr.scolia.mobile.core.imagePhotoClasse
import fr.scolia.mobile.core.motAuxFamilles
import fr.scolia.mobile.core.photosClasse
import fr.scolia.mobile.core.photosClasseFamille
import fr.scolia.mobile.core.publierPhotoClasse
import fr.scolia.mobile.core.retirerPhotoClasse
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.util.Base64

private fun <T> lu(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

/** Exécute une écriture et rend le message à afficher. */
internal suspend fun action(modele: AppModele, bloc: suspend () -> String): String? = try {
    bloc()
} catch (e: ErreurApi.NonAuthentifie) {
    modele.sessionPerdue()
    null
} catch (e: ErreurApi.AppliTropAncienne) {
    MiseAJour.exiger(e.message)
    null
} catch (e: kotlinx.coroutines.CancellationException) {
    throw e
} catch (e: Exception) {
    e.message ?: "Action impossible."
}

/** Image d'une photo, réduite au décodage pour tenir en mémoire. */
@Composable
private fun ImagePhoto(modele: AppModele, photo: PhotoClasse, eleveId: String?) {
    val client = modele.client!!
    var image by remember(photo.id) { mutableStateOf<androidx.compose.ui.graphics.ImageBitmap?>(null) }
    var echec by remember(photo.id) { mutableStateOf(false) }
    LaunchedEffect(photo.id) {
        action(modele) {
            val octets = client.imagePhotoClasse(photo.id, eleveId)
            image = withContext(Dispatchers.Default) {
                val bornes = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                BitmapFactory.decodeByteArray(octets, 0, octets.size, bornes)
                var reduction = 1
                while (bornes.outWidth / reduction > 1600) reduction *= 2
                BitmapFactory.decodeByteArray(octets, 0, octets.size, BitmapFactory.Options().apply { inSampleSize = reduction })?.asImageBitmap()
            }
            ""
        }
        echec = image == null
    }
    image?.let { Image(it, contentDescription = photo.legende.ifBlank { "Photo de la classe" }, modifier = Modifier.fillMaxWidth()) }
        ?: Text(if (echec) "Image indisponible." else "Chargement de l'image…")
}

@Composable
fun SectionMotFamilles(modele: AppModele, classe: ClasseEcole, jour: String) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var corps by remember(classe.id) { mutableStateOf("") }
    var message by remember(classe.id) { mutableStateOf<String?>(null) }
    var confirmer by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    Chargeur("ecole-mot:${classe.id}", modele::sessionPerdue, { lu(client.classeEcole(classe.id, jour)) }) { detail, _ ->
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("Un mot au carnet pour les ${detail.eleves.size} élèves de la classe.")
            OutlinedTextField(corps, { corps = it; message = null }, label = { Text("Votre mot") }, modifier = Modifier.fillMaxWidth().testTag("ecole-mot-corps"))
            Button(
                onClick = { confirmer = true },
                enabled = !envoi && corps.isNotBlank() && detail.eleves.isNotEmpty(),
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("ecole-mot-envoyer"),
            ) { Text("Envoyer aux familles") }
            message?.let { Text(it) }
        }
        if (confirmer) {
            AlertDialog(
                onDismissRequest = { confirmer = false },
                properties = DIALOGUE_SECURISE,
                title = { Text("Envoyer ce mot ?") },
                text = { Text("Il partira aux familles des ${detail.eleves.size} élèves et ne pourra pas être repris.") },
                confirmButton = {
                    TextButton(onClick = {
                        confirmer = false
                        envoi = true
                        portee.launch {
                            val ids = detail.eleves.map { it.id }
                            message = action(modele) {
                                val bilan = modele.cles.executer("ecole-mot:${classe.id}:${corps.hashCode()}") { k -> client.motAuxFamilles(ids, corps, k) }
                                corps = ""
                                EcolePhotos.phraseBilan(bilan)
                            }
                            envoi = false
                        }
                    }) { Text("Envoyer") }
                },
                dismissButton = { TextButton(onClick = { confirmer = false }) { Text("Annuler") } },
            )
        }
    }
}

@Composable
fun SectionPhotos(modele: AppModele, classe: ClasseEcole) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    val contexte = LocalContext.current
    var image by remember(classe.id) { mutableStateOf<Uri?>(null) }
    var legende by remember(classe.id) { mutableStateOf("") }
    var coches by remember(classe.id) { mutableStateOf<Set<String>>(emptySet()) }
    var atteste by remember(classe.id) { mutableStateOf(false) }
    var message by remember(classe.id) { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var essai by remember { mutableIntStateOf(0) }
    val choisir = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri: Uri? ->
        if (uri != null) { image = uri; atteste = false; message = null }
    }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text("Visibles des seules familles de la classe, dans le respect du droit à l'image.", style = MaterialTheme.typography.bodySmall)
        OutlinedButton(
            onClick = { choisir.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) },
            enabled = !envoi,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("ecole-photo-choisir"),
        ) { Text(if (image == null) "Choisir une photo" else "Photo choisie (changer)") }
        OutlinedTextField(legende, { legende = it }, label = { Text("Légende (facultative)") }, modifier = Modifier.fillMaxWidth())
        Chargeur("ecole-photo-eleves:${classe.id}", modele::sessionPerdue, { lu(client.elevesPhotoClasse(classe.id)) }) { eleves, _ ->
            Column {
                Text("Élèves reconnaissables sur la photo", style = MaterialTheme.typography.titleSmall)
                eleves.forEach { e ->
                    if (e.autorise) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Checkbox(e.eleveId in coches, { coche -> coches = if (coche) coches + e.eleveId else coches - e.eleveId })
                            Text("${e.prenom} ${e.nom}")
                        }
                    } else {
                        Text("${e.prenom} ${e.nom} : pas d'autorisation, ne doit pas apparaître", color = MaterialTheme.colorScheme.error)
                    }
                }
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Checkbox(atteste, { atteste = it }, modifier = Modifier.testTag("ecole-photo-atteste"))
            Text("Aucun autre enfant n'est reconnaissable.")
        }
        Button(
            onClick = {
                val refus = EcolePhotos.erreur(image != null, legende, atteste)
                val uri = image
                if (refus != null || uri == null) { message = refus; return@Button }
                envoi = true
                portee.launch {
                    message = action(modele) {
                        val type = contexte.contentResolver.getType(uri) ?: "image/jpeg"
                        val octets = withContext(Dispatchers.IO) { contexte.contentResolver.openInputStream(uri)?.use { it.readBytes() } }
                        if (octets == null) {
                            "Image illisible."
                        } else {
                            val saisie = PhotoClasseSaisie(legende, type, Base64.getEncoder().encodeToString(octets), coches.toList(), atteste)
                            modele.cles.executer("ecole-photo:${classe.id}:$uri:${saisie.hashCode()}") { k -> client.publierPhotoClasse(classe.id, saisie, k) }
                            image = null
                            legende = ""
                            coches = emptySet()
                            atteste = false
                            essai++
                            "Photo publiée aux familles de la classe."
                        }
                    }
                    envoi = false
                }
            },
            enabled = !envoi,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("ecole-photo-publier"),
        ) { Text("Publier") }
        message?.let { Text(it) }
        Chargeur("ecole-photos:${classe.id}:$essai", modele::sessionPerdue, { lu(client.photosClasse(classe.id)) }) { photos, _ ->
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (photos.isEmpty()) Text("Aucune photo publiée.")
                photos.forEach { p ->
                    ImagePhoto(modele, p, null)
                    Text("${p.legende} (${dateFr(p.publieeLe.take(10))})")
                    if (!p.visibleFamilles) Text("Autorisation retirée : les familles ne la voient plus.", color = MaterialTheme.colorScheme.error)
                    TextButton(onClick = {
                        portee.launch {
                            message = action(modele) {
                                modele.cles.executer("ecole-photo-retirer:${p.id}") { k -> client.retirerPhotoClasse(p.id, k) }
                                essai++
                                "Photo retirée et effacée."
                            }
                        }
                    }) { Text("Retirer") }
                }
            }
        }
    }
}

/** Photos de la classe de l'enfant, pour sa famille. */
@Composable
fun PhotosFamille(modele: AppModele, eleveId: String) {
    val client = modele.client!!
    Chargeur("fam-photos:$eleveId", modele::sessionPerdue, { lu(client.photosClasseFamille(eleveId)) }) { photos, _ ->
        if (photos.isNotEmpty()) {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("Photos de la classe", style = MaterialTheme.typography.titleMedium)
                Text("Réservées aux familles de la classe : merci de ne pas les rediffuser.", style = MaterialTheme.typography.bodySmall)
                photos.forEach { p ->
                    ImagePhoto(modele, p, eleveId)
                    Text("${p.legende} (${dateFr(p.publieeLe.take(10))})")
                }
            }
        }
    }
}
