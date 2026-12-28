package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.core.EleveSuivi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.OffreStage
import fr.scolia.mobile.core.OffresStage
import fr.scolia.mobile.core.avenantsStage
import fr.scolia.mobile.core.candidaterOffreStage
import fr.scolia.mobile.core.candidaturesStage
import fr.scolia.mobile.core.demanderAvenantStage
import fr.scolia.mobile.core.elevesSuivisStage
import fr.scolia.mobile.core.offresStage
import fr.scolia.mobile.core.retirerCandidatureStage
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/** Offres de stage ouvertes et candidatures de l'élève. Le dépôt d'une offre se fait sur le web. */
@Composable
fun OffresEtCandidatures(modele: AppModele) {
    val client = modele.client!!
    var version by remember { mutableStateOf(0) }
    val portee = rememberCoroutineScope()
    var erreur by remember { mutableStateOf<String?>(null) }
    Chargeur("offres-stage-$version", modele::sessionPerdue, {
        Lecture(Triple(client.offresStage(), client.candidaturesStage(), client.elevesSuivisStage()), false, System.currentTimeMillis())
    }) { (offres, candidatures, eleves), _ ->
        val ouvertes = OffresStage.ouvertes(offres)
        Text("Offres de stage")
        if (ouvertes.isEmpty()) Text("Aucune offre ouverte.", Modifier.testTag("offres-vide"))
        ouvertes.forEach { o -> CarteOffre(modele, o, eleves) { version++ } }
        if (candidatures.isNotEmpty()) Text("Mes candidatures")
        candidatures.forEach { c ->
            Ligne(c.intitule, "${c.eleve} · ${c.organisme} · ${OffresStage.etatCandidature(c.etat)}")
            if (OffresStage.retirable(c.etat)) {
                OutlinedButton({
                    erreur = null
                    portee.launch {
                        try {
                            client.retirerCandidatureStage(c.id)
                            version++
                        } catch (e: CancellationException) {
                            throw e
                        } catch (e: Exception) {
                            erreur = e.message
                        }
                    }
                }, Modifier.fillMaxWidth().testTag("candidature-retirer-${c.id}")) { Text("Retirer") }
            }
        }
        MessageErreur(erreur)
        HorizontalDivider()
    }
}

@Composable
private fun CarteOffre(modele: AppModele, o: OffreStage, eleves: List<EleveSuivi>, fait: () -> Unit) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var ouvert by remember(o.id) { mutableStateOf(false) }
    var eleve by remember(o.id) { mutableStateOf(eleves.firstOrNull()?.eleveId) }
    var message by remember(o.id) { mutableStateOf("") }
    var erreur by remember(o.id) { mutableStateOf<String?>(null) }
    var enCours by remember(o.id) { mutableStateOf(false) }
    // La même clé pour les nouvelles tentatives de ce formulaire : une réponse perdue ne double rien.
    val cle = remember(o.id) { UUID.randomUUID().toString() }
    Ligne(o.intitule, OffresStage.detail(o), modifier = Modifier.testTag("offre-${o.id}"))
    o.description?.let { Text(it) }
    o.conditions?.let { Text(it) }
    if (eleves.isEmpty()) return
    OutlinedButton({ ouvert = !ouvert }, Modifier.fillMaxWidth().testTag("offre-candidater-${o.id}")) { Text("Candidater") }
    if (!ouvert) return
    if (eleves.size > 1) {
        eleves.forEach { e ->
            OutlinedButton({ eleve = e.eleveId }, Modifier.fillMaxWidth()) { Text(if (eleve == e.eleveId) "● ${e.eleve}" else e.eleve) }
        }
    }
    OutlinedTextField(message, { message = it }, Modifier.fillMaxWidth().testTag("offre-message"), label = { Text("Quelques mots de motivation") })
    Button(
        onClick = {
            val pour = eleve ?: return@Button
            enCours = true
            erreur = null
            portee.launch {
                try {
                    client.candidaterOffreStage(o.id, pour, message, cle)
                    ouvert = false
                    fait()
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    erreur = e.message
                }
                enCours = false
            }
        },
        enabled = !enCours && eleve != null,
        modifier = Modifier.fillMaxWidth().testTag("offre-envoyer"),
    ) { Text("Envoyer ma candidature") }
    MessageErreur(erreur)
}

/** Demandes d'avenant déjà faites pour ce stage, et la demande d'un changement. */
@Composable
fun AvenantsDuStage(modele: AppModele, stageId: String) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var ouvert by remember(stageId) { mutableStateOf(false) }
    var motif by remember(stageId) { mutableStateOf("") }
    var erreur by remember(stageId) { mutableStateOf<String?>(null) }
    var enCours by remember(stageId) { mutableStateOf(false) }
    var version by remember(stageId) { mutableStateOf(0) }
    val cle = remember(stageId, version) { UUID.randomUUID().toString() }
    OutlinedButton({ ouvert = !ouvert }, Modifier.fillMaxWidth().testTag("avenant-ouvrir")) { Text("Changement de dates ou de tuteur") }
    if (!ouvert) return
    Chargeur("avenants-$stageId-$version", modele::sessionPerdue, {
        Lecture(client.avenantsStage().filter { it.stageId == stageId }, false, System.currentTimeMillis())
    }) { liste, _ ->
        liste.forEach { a -> Ligne(OffresStage.etatAvenant(a.etat), listOfNotNull(a.motif, a.reponse).joinToString(" · ")) }
    }
    OutlinedTextField(motif, { motif = it }, Modifier.fillMaxWidth().testTag("avenant-motif"), label = { Text("Ce qui doit changer, et pourquoi") })
    Button(
        onClick = {
            enCours = true
            erreur = null
            portee.launch {
                try {
                    client.demanderAvenantStage(stageId, motif, cle)
                    motif = ""
                    version++
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    erreur = e.message
                }
                enCours = false
            }
        },
        enabled = !enCours && motif.isNotBlank(),
        modifier = Modifier.fillMaxWidth().testTag("avenant-envoyer"),
    ) { Text("Envoyer la demande") }
    MessageErreur(erreur)
}
