package fr.scolia.mobile.app.ecrans

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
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
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.ReunionDetail
import fr.scolia.mobile.core.Reunions
import fr.scolia.mobile.core.emargerReunion
import fr.scolia.mobile.core.mesReunions
import fr.scolia.mobile.core.reunion
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Mes réunions » (une ligne dans [RegistreEcrans]). */
val ecranReunions = EcranDeclare(Reunions.MODULE) { m, _, _ -> EcranReunions(m) }

/** Mes réunions (socle 19, AG7) : lecture directe, seule la signature de présence écrit (confirmée). */
@Composable
fun EcranReunions(modele: AppModele) {
    val client = modele.client!!
    var choisie by remember { mutableStateOf<String?>(null) }
    var version by remember { mutableIntStateOf(0) }

    BackHandler(enabled = choisie != null) { choisie = null }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mes réunions")
        val id = choisie
        if (id == null) {
            OutlinedButton(onClick = { version++ }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Actualiser") }
            Chargeur("reunions-$version", modele::sessionPerdue, {
                Lecture(client.mesReunions().reunions, false, System.currentTimeMillis())
            }) { liste, _ ->
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (liste.isEmpty()) Text("Aucune réunion.")
                    liste.forEach { r ->
                        Text(r.titre, style = MaterialTheme.typography.titleSmall)
                        Text(Reunions.quand(r.jour, r.heureDebut))
                        Text("${Reunions.libelleType(r.typeReunion)} · ${Reunions.libelleEtat(r.etat)}")
                        OutlinedButton(onClick = { choisie = r.id }, modifier = Modifier.heightIn(min = 48.dp).testTag("reunion-${r.id}")) { Text("Ouvrir") }
                        HorizontalDivider()
                    }
                }
            }
        } else {
            OutlinedButton(onClick = { choisie = null }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Retour aux réunions") }
            Chargeur("reunion-$id-$version", modele::sessionPerdue, {
                Lecture(client.reunion(id), false, System.currentTimeMillis())
            }) { d, _ -> DetailReunion(modele, d) { version++ } }
        }
    }
}

@Composable
private fun DetailReunion(modele: AppModele, d: ReunionDetail, recharger: () -> Unit) {
    val client = modele.client!!
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var confirmer by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()

    fun signer() {
        envoi = true
        erreur = null
        portee.launch {
            try {
                modele.cles.executer("reunion-emarger:${d.id}") { k -> client.emargerReunion(d.id, k) }
                recharger()
            } catch (x: kotlinx.coroutines.CancellationException) {
                throw x
            } catch (x: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (x: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(x.message)
            } catch (x: ErreurApi.HorsLigne) {
                erreur = "Pas de réseau : la signature n'est peut-être pas passée. Actualisez avant de recommencer."
            } catch (x: Exception) {
                erreur = x.message
            } finally {
                envoi = false
            }
        }
    }

    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(d.titre, style = MaterialTheme.typography.titleMedium)
        Text(Reunions.quand(d.jour, d.heureDebut, d.heureFin))
        Text(Reunions.libelleType(d.typeReunion))
        d.lieu?.let { Text("Lieu : $it") }
        d.organisateurNom?.let { Text("Organisée par $it") }
        d.secretaireNom?.let { Text("Secrétaire de séance : $it") }
        if (d.statutEvenement == "annule") Text("Annulée" + d.motifAnnulation?.let { " : $it" }.orEmpty())
        Reunions.convocation(d)?.let { Text(it) }
        d.maPresence?.let { Text("Ma présence : ${Reunions.libellePresence(it)}") }
        MessageErreur(erreur)
        if (Reunions.peutSigner(d)) {
            Button(onClick = { confirmer = true }, enabled = !envoi, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("reunion-signer")) {
                Text("Signer ma présence")
            }
        }
        Text("Ordre du jour", style = MaterialTheme.typography.titleSmall)
        if (d.points.isEmpty()) Text("Pas encore d'ordre du jour.")
        d.points.forEachIndexed { i, p -> Text("${i + 1}. ${Reunions.point(p)}") }
        Text("Compte rendu", style = MaterialTheme.typography.titleSmall)
        Text(Reunions.compteRenduDiffuse(d) ?: "Pas encore diffusé.")
    }

    if (confirmer) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { confirmer = false },
            title = { Text("Signer votre présence ?") },
            text = { Text(d.titre) },
            confirmButton = { TextButton(modifier = Modifier.testTag("reunion-confirmer"), onClick = { confirmer = false; signer() }) { Text("Signer") } },
            dismissButton = { TextButton(onClick = { confirmer = false }) { Text("Retour") } },
        )
    }
}
