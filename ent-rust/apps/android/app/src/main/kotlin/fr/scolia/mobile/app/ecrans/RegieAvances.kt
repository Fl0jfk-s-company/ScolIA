package fr.scolia.mobile.app.ecrans

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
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
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.DepenseRegieMobile
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.FichierRegieBody
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MODULE_REGIE_AVANCES
import fr.scolia.mobile.core.RegieAvances
import fr.scolia.mobile.core.RegieMobile
import fr.scolia.mobile.core.SaisirDepenseRegieBody
import fr.scolia.mobile.core.depensesRegie
import fr.scolia.mobile.core.deposerJustificatifRegie
import fr.scolia.mobile.core.regiesAvances
import fr.scolia.mobile.core.saisirDepenseRegie
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.time.LocalDate

// Régie d'avances (socle 48, CG4b) : le régisseur voit sa régie, saisit une petite dépense et photographie le justificatif dans le délai
// (48 h par défaut). Création, avance, validation et clôture : web. Le serveur juge tout (plafond, espèces attendues, délai, droits).

/** Taille maximale de la photo, alignée sur le serveur (qui reste juge). */
private const val PHOTO_MAX_OCTETS = 10 * 1024 * 1024

val ecranRegieAvances = EcranDeclare(MODULE_REGIE_AVANCES) { m, _, _ -> EcranRegieAvances(m) }

private fun <T> directe(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

/** Lit la photo choisie ; `null` si elle est vide ou trop lourde. */
private suspend fun lirePhoto(contexte: android.content.Context, uri: Uri): FichierRegieBody? = withContext(Dispatchers.IO) {
    val r = contexte.contentResolver
    val octets = r.openInputStream(uri)?.use { it.readBytes() } ?: return@withContext null
    if (octets.isEmpty() || octets.size > PHOTO_MAX_OCTETS) return@withContext null
    val mime = r.getType(uri) ?: "image/jpeg"
    FichierRegieBody("justificatif.${if (mime.endsWith("png")) "png" else "jpg"}", mime, RegieAvances.encoder(octets))
}

@Composable
fun EcranRegieAvances(modele: AppModele) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Régie d'avances")
        Chargeur("regie-$version", modele::sessionPerdue, { directe(client.regiesAvances()) }) { regies, _ ->
            if (regies.isEmpty()) Text("Aucune régie ne t'est confiée.")
            regies.forEach { r -> Regie(modele, r) { version++ } }
        }
    }
}

@Composable
private fun Regie(modele: AppModele, r: RegieMobile, apres: () -> Unit) {
    val client = modele.client!!
    Text("${r.code} — ${r.libelle}", style = MaterialTheme.typography.titleSmall)
    Text(RegieAvances.resume(r))
    RegieAvances.alerte(r)?.let { MessageErreur(it) }
    if (r.etat == "active" && r.avanceConsentie) NouvelleDepense(modele, r, apres)
    Text("Mes dépenses", style = MaterialTheme.typography.titleSmall)
    Chargeur("regie-depenses-${r.id}-${r.nbAJustifier}-${r.especesAttenduesCentimes}", modele::sessionPerdue, { directe(client.depensesRegie(r.id)) }) { l, _ ->
        if (l.isEmpty()) Text("Aucune dépense.")
        l.forEach { d -> Depense(modele, d, apres) }
    }
}

@Composable
private fun Depense(modele: AppModele, d: DepenseRegieMobile, apres: () -> Unit) {
    val client = modele.client!!
    val contexte = LocalContext.current
    val portee = rememberCoroutineScope()
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val choisir = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        envoi = true
        erreur = null
        portee.launch {
            try {
                val photo = lirePhoto(contexte, uri)
                if (photo == null) {
                    erreur = "Cette photo est vide ou dépasse 10 Mo."
                } else {
                    modele.cles.executer("regie-justificatif:${d.id}:${photo.contenuBase64.hashCode()}") { k -> client.deposerJustificatifRegie(d.id, photo, k) }
                    apres()
                }
            } catch (x: kotlinx.coroutines.CancellationException) {
                throw x
            } catch (x: Exception) {
                when (x) {
                    is ErreurApi.NonAuthentifie -> modele.sessionPerdue()
                    is ErreurApi.AppliTropAncienne -> MiseAJour.exiger(x.message)
                    is ErreurApi.HorsLigne -> erreur = "Pas de réseau : la photo n'est pas partie. Réessaie, elle ne sera pas déposée deux fois."
                    else -> erreur = x.message
                }
            } finally {
                envoi = false
            }
        }
    }
    Ligne("${d.numero} · ${RegieAvances.euros(d.montantCentimes)} · ${d.libelle}", listOfNotNull(RegieAvances.detail(d).ifBlank { null }, if (d.etat == "a_justifier") "à justifier avant le ${d.echeanceJustificatif.take(10)}" else null).joinToString(" — ").ifBlank { null }, droite = RegieAvances.libelleEtat(d.etat))
    MessageErreur(erreur)
    if (RegieAvances.justifiable(d)) {
        OutlinedButton(onClick = { choisir.launch("image/*") }, enabled = !envoi, modifier = Modifier.heightIn(min = 48.dp).testTag("regie-photo-${d.id}")) {
            Text(if (d.aJustificatif) "Remplacer la photo du justificatif" else "Photographier le justificatif")
        }
    }
}

/** Saisie d'une dépense : montant, objet, commerçant (facultatif), photo choisie à la volée (facultative maintenant). Clé d'idempotence par saisie. */
@Composable
private fun NouvelleDepense(modele: AppModele, r: RegieMobile, apres: () -> Unit) {
    val client = modele.client!!
    val contexte = LocalContext.current
    val portee = rememberCoroutineScope()
    var montant by remember { mutableStateOf("") }
    var objet by remember { mutableStateOf("") }
    var commercant by remember { mutableStateOf("") }
    var photo by remember { mutableStateOf<FichierRegieBody?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val choisir = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        portee.launch {
            val p = try { lirePhoto(contexte, uri) } catch (x: kotlinx.coroutines.CancellationException) { throw x } catch (x: Exception) { null }
            if (p == null) erreur = "Cette photo est vide ou dépasse 10 Mo." else { photo = p; erreur = null }
        }
    }

    Text("Saisir une dépense (jusqu'à ${RegieAvances.euros(r.disponibleDepenseCentimes)})", style = MaterialTheme.typography.titleSmall)
    MessageErreur(erreur)
    OutlinedTextField(value = montant, onValueChange = { montant = it }, label = { Text("Montant (€)") }, modifier = Modifier.fillMaxWidth().testTag("regie-montant"))
    OutlinedTextField(value = objet, onValueChange = { objet = it }, label = { Text("Objet de la dépense") }, modifier = Modifier.fillMaxWidth().testTag("regie-objet"))
    OutlinedTextField(value = commercant, onValueChange = { commercant = it }, label = { Text("Commerçant (facultatif)") }, modifier = Modifier.fillMaxWidth().testTag("regie-commercant"))
    OutlinedButton(onClick = { choisir.launch("image/*") }, enabled = !envoi, modifier = Modifier.heightIn(min = 48.dp).testTag("regie-joindre")) {
        Text(if (photo == null) "Joindre la photo du ticket" else "Photo jointe : changer")
    }
    Button(
        onClick = {
            val centimes = RegieAvances.centimes(montant) ?: return@Button
            val corps = SaisirDepenseRegieBody(LocalDate.now().toString(), centimes, objet.trim(), commercant.trim().ifEmpty { null }, photo)
            envoi = true
            erreur = null
            portee.launch {
                try {
                    modele.cles.executer("regie-depense:${r.id}:${corps.dateDepense}:$centimes:${corps.libelle}") { k -> client.saisirDepenseRegie(r.id, corps, k) }
                    montant = ""
                    objet = ""
                    commercant = ""
                    photo = null
                    apres()
                } catch (x: kotlinx.coroutines.CancellationException) {
                    throw x
                } catch (x: Exception) {
                    when (x) {
                        is ErreurApi.NonAuthentifie -> modele.sessionPerdue()
                        is ErreurApi.AppliTropAncienne -> MiseAJour.exiger(x.message)
                        is ErreurApi.HorsLigne -> erreur = "Pas de réseau : la dépense n'est pas partie. Réessaie, elle ne sera pas saisie deux fois."
                        else -> erreur = x.message
                    }
                } finally {
                    envoi = false
                }
            }
        },
        enabled = !envoi && RegieAvances.depenseValide(montant, objet),
        modifier = Modifier.heightIn(min = 48.dp).testTag("regie-envoyer"),
    ) { Text("Enregistrer la dépense") }
}
