package fr.scolia.mobile.app.ecrans

import android.net.Uri
import android.provider.OpenableColumns
import android.util.Base64
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.Button
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.AbsencesFamille
import fr.scolia.mobile.core.AppelParent
import fr.scolia.mobile.core.EnfantFamille
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.FichierPiece
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.declarerAbsenceFamille
import fr.scolia.mobile.core.episodesFamille
import fr.scolia.mobile.core.joindrePiece
import fr.scolia.mobile.core.motifsAccueil
import java.time.LocalDate
import java.time.ZoneId
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private fun <T> directAbs(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

/** Famille : annoncer une absence et joindre une pièce aux absences qui en attendent une. */
@Composable
internal fun ActionsAbsencesFamille(modele: AppModele, enfant: EnfantFamille, recharger: () -> Unit) {
    var saisie by remember(enfant.id) { mutableStateOf(false) }
    var message by remember(enfant.id) { mutableStateOf<String?>(null) }
    message?.let { Text(it) }
    if (saisie) {
        SaisieAbsence(modele, enfant, { saisie = false }) { saisie = false; message = it; recharger() }
    } else {
        Button(
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("absence-annoncer"),
            onClick = { message = null; saisie = true },
        ) { Text("Annoncer une absence") }
    }
    PiecesAJoindre(modele, enfant) { message = it; recharger() }
}

@Composable
private fun SaisieAbsence(modele: AppModele, enfant: EnfantFamille, fermer: () -> Unit, fait: (String) -> Unit) {
    val client = modele.client!!
    var debut by remember { mutableStateOf(LocalDate.now(ZoneId.of("Europe/Paris")).toString()) }
    var fin by remember { mutableStateOf("") }
    var motif by remember { mutableStateOf("") }
    var commentaire by remember { mutableStateOf("") }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedTextField(debut, { debut = it }, label = { Text("Premier jour (AAAA-MM-JJ)") }, singleLine = true, modifier = Modifier.fillMaxWidth())
        OutlinedTextField(fin, { fin = it }, label = { Text("Dernier jour (vide : un seul jour)") }, singleLine = true, modifier = Modifier.fillMaxWidth())
        Chargeur("absence-famille-motifs", modele::sessionPerdue, { directAbs(AppelParent.motifsProposes(client.motifsAccueil())) }) { motifs, _ ->
            Column(Modifier.selectableGroup()) {
                motifs.forEach { m ->
                    Row(
                        Modifier.fillMaxWidth().heightIn(min = 48.dp).selectable(selected = motif == m.code, role = Role.RadioButton, onClick = { motif = m.code }),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        RadioButton(selected = motif == m.code, onClick = null)
                        Text(m.libelle, Modifier.padding(start = 8.dp))
                    }
                }
            }
        }
        OutlinedTextField(commentaire, { commentaire = it }, label = { Text("Commentaire (facultatif)") }, modifier = Modifier.fillMaxWidth())
        MessageErreur(erreur)
        Button(
            enabled = !envoi,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("absence-envoyer"),
            onClick = {
                erreur = AbsencesFamille.erreur(debut, fin, motif, commentaire)
                val corps = AbsencesFamille.corps(enfant.id, debut, fin, motif, commentaire) ?: return@Button
                envoi = true
                portee.launch {
                    try {
                        modele.cles.executer(AbsencesFamille.intention(corps)) { k -> client.declarerAbsenceFamille(corps, k) }
                        fait("Absence annoncée : la vie scolaire est prévenue.")
                    } catch (e: ErreurApi.NonAuthentifie) {
                        modele.sessionPerdue()
                    } catch (e: kotlinx.coroutines.CancellationException) {
                        throw e
                    } catch (e: Exception) {
                        erreur = e.message
                    } finally {
                        envoi = false
                    }
                }
            },
        ) { Text("Envoyer") }
        OutlinedButton(onClick = fermer, enabled = !envoi, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text("Annuler") }
    }
}

@Composable
private fun PiecesAJoindre(modele: AppModele, enfant: EnfantFamille, fait: (String) -> Unit) {
    val client = modele.client!!
    val contexte = LocalContext.current
    val portee = rememberCoroutineScope()
    var episode by remember(enfant.id) { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember(enfant.id) { mutableStateOf<String?>(null) }
    var version by remember(enfant.id) { mutableStateOf(0) }

    fun deposer(u: Uri, id: String) {
        envoi = true
        erreur = null
        portee.launch {
            try {
                val fichier = withContext(Dispatchers.IO) {
                    val octets = contexte.contentResolver.openInputStream(u)?.use { it.readBytes() } ?: error("Fichier illisible.")
                    require(octets.size <= AbsencesFamille.OCTETS_MAX) { "Le fichier dépasse 8 Mo." }
                    val nom = contexte.contentResolver.query(u, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
                        ?.use { c -> if (c.moveToFirst()) c.getString(0) else null } ?: "piece"
                    FichierPiece(nom, contexte.contentResolver.getType(u) ?: "application/octet-stream", Base64.encodeToString(octets, Base64.NO_WRAP))
                }
                modele.cles.executer("piece:$id:${fichier.nom}", famille = "piece:$id:") { k -> client.joindrePiece(id, fichier, k) }
                version += 1
                fait("Pièce envoyée à la vie scolaire.")
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                erreur = e.message
            } finally {
                envoi = false
            }
        }
    }

    val choisir = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { u ->
        val id = episode
        if (u != null && id != null) deposer(u, id)
    }
    Chargeur("episodes-${enfant.id}-$version", modele::sessionPerdue, { directAbs(AbsencesFamille.aCompleter(client.episodesFamille(enfant.id))) }) { l, _ ->
        if (l.isNotEmpty()) {
            Titre("Joindre un justificatif")
            MessageErreur(erreur)
            l.forEach { a ->
                Ligne(if (a.jourDebut == a.jourFin) "Le ${dateFr(a.jourDebut)}" else "Du ${dateFr(a.jourDebut)} au ${dateFr(a.jourFin)}", a.libelle)
                OutlinedButton(
                    enabled = !envoi,
                    modifier = Modifier.heightIn(min = 48.dp),
                    onClick = { episode = a.id; choisir.launch(arrayOf("image/*", "application/pdf")) },
                ) { Text("Choisir un fichier") }
            }
        }
    }
}
