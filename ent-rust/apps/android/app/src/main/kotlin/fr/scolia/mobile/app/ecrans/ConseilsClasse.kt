package fr.scolia.mobile.app.ecrans

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Card
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ConseilClasse
import fr.scolia.mobile.core.ConseilClasseVue
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.EleveConseil
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.PreparationConseil
import fr.scolia.mobile.core.VoeuAvisVue
import fr.scolia.mobile.core.avisVoeuConseil
import fr.scolia.mobile.core.conseilsClasse
import fr.scolia.mobile.core.deciderConseil
import fr.scolia.mobile.core.preparationConseil
import kotlinx.coroutines.launch
import java.time.LocalDate
import java.time.ZoneId

/** Déclaration de l'écran « Conseils de classe » (une ligne dans [RegistreEcrans]). */
val ecranConseilsClasse = EcranDeclare(ConseilClasse.MODULE) { m, _, _ -> EcranConseilsClasse(m) }

private fun <T> directConseil(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

/**
 * Conseils de classe (socle 21, EVA-08 et EVA-09) : les conseils que le personnel peut préparer, le tableau de préparation
 * (moyennes, appréciations manquantes, vie scolaire quand l'acteur la suit) et, pour la direction ou le professeur principal,
 * la décision du conseil pour chaque élève (appréciation, mention, décision, avis d'orientation) et l'avis sur les vœux.
 * Le serveur décide de tout. L'appli ne propose ni ne remplit rien : chaque enregistrement est un geste explicite.
 */
@Composable
fun EcranConseilsClasse(modele: AppModele) {
    var ouvert by remember { mutableStateOf<String?>(null) }
    if (ouvert != null) BackHandler { ouvert = null }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        val id = ouvert
        if (id == null) ListeConseils(modele) { ouvert = it } else PreparationVue(modele, id) { ouvert = null }
    }
}

@Composable
private fun ListeConseils(modele: AppModele, ouvrir: (String) -> Unit) {
    val aujourdhui = LocalDate.now(ZoneId.of("Europe/Paris")).toString()
    Titre("Conseils de classe")
    Chargeur("conseils-liste", modele::sessionPerdue, { directConseil(modele.client!!.conseilsClasse()) }) { l, _ ->
        val tries = ConseilClasse.conseilsTries(l, aujourdhui)
        if (tries.isEmpty()) Text("Aucun conseil à préparer pour le moment.")
        tries.forEach { c ->
            Ligne(ConseilClasse.libelleConseil(c), ConseilClasse.detailConseil(c), ConseilClasse.libelleStatut(c.statut))
            OutlinedButton(
                onClick = { ouvrir(c.id) },
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("conseil-ouvrir-${c.id}"),
            ) { Text("Préparer ce conseil") }
            HorizontalDivider()
        }
    }
    Text("La planification des conseils et l'arrêt des périodes se font sur le web.", style = MaterialTheme.typography.bodySmall)
}

@Composable
private fun PreparationVue(modele: AppModele, id: String, retour: () -> Unit) {
    var version by remember { mutableIntStateOf(0) }
    var message by remember { mutableStateOf<String?>(null) }
    val fini: (String?) -> Unit = { message = it ?: "Enregistré."; version++ }
    OutlinedButton(onClick = retour, modifier = Modifier.heightIn(min = 48.dp).testTag("conseil-retour")) { Text("Retour aux conseils") }
    message?.let { Text(it, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite }.testTag("conseil-message")) }
    Chargeur("conseil-$id-$version", modele::sessionPerdue, { directConseil(modele.client!!.preparationConseil(id)) }) { p, _ ->
        Titre(ConseilClasse.libelleConseil(p.conseil))
        Text(ConseilClasse.detailConseil(p.conseil))
        Text("Moyenne de la classe : ${ConseilClasse.libelleMoyenne(p.moyenneClasse)}")
        Text(ConseilClasse.progression(p), modifier = Modifier.testTag("conseil-progression"))
        ConseilClasse.alertes(p).forEach { Text(it, color = MaterialTheme.colorScheme.error) }
        if (!p.peutDecider) Text("Lecture seule : seuls la direction et le professeur principal enregistrent les décisions.", style = MaterialTheme.typography.bodySmall)
        p.eleves.forEach { e -> EleveVue(modele, p, e, fini) }
    }
}

@Composable
private fun EleveVue(modele: AppModele, p: PreparationConseil, e: EleveConseil, termine: (String?) -> Unit) {
    var decider by remember(e.eleveId) { mutableStateOf(false) }
    var voeu by remember(e.eleveId) { mutableStateOf<VoeuAvisVue?>(null) }
    Card(Modifier.fillMaxWidth().testTag("conseil-eleve-${e.eleveId}")) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(ConseilClasse.nomEleve(e), style = MaterialTheme.typography.titleMedium)
            Text(ConseilClasse.libelleMoyenne(e.moyenneGenerale))
            ConseilClasse.libelleVieScolaire(e)?.let { Text(it, style = MaterialTheme.typography.bodyMedium) }
            if (e.appreciationsManquantes.isNotEmpty()) {
                Text("Appréciation manquante : ${e.appreciationsManquantes.joinToString(", ")}", color = MaterialTheme.colorScheme.error)
            }
            e.appreciationGenerale?.takeIf { it.isNotBlank() }?.let { Text("Appréciation générale : $it", style = MaterialTheme.typography.bodyMedium) }
            ConseilClasse.libelleDecisionPrise(e.decision)?.let { Text("Décision : $it", modifier = Modifier.testTag("conseil-decision-${e.eleveId}")) }
            e.decision?.appreciation?.takeIf { it.isNotBlank() }?.let { Text("Conseil : $it", style = MaterialTheme.typography.bodyMedium) }
            e.voeux.forEach { v ->
                Text("Vœu ${v.rang} : ${v.filiereLibelle} · avis ${ConseilClasse.libelleAvis(v.avis) ?: "non donné"}", style = MaterialTheme.typography.bodyMedium)
                if (ConseilClasse.peutDonnerAvis(p.conseil, p.peutDecider)) {
                    OutlinedButton(
                        onClick = { voeu = v },
                        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("conseil-avis-${v.voeuId}"),
                    ) { Text("Donner l'avis du conseil") }
                }
            }
            if (ConseilClasse.peutSaisirDecision(p.conseil, p.peutDecider, e)) {
                OutlinedButton(
                    onClick = { decider = true },
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("conseil-decider-${e.eleveId}"),
                ) { Text(if (e.decision == null) "Enregistrer la décision" else "Modifier la décision") }
            }
        }
    }
    if (decider) DecisionDialogue(modele, p.conseil, e, { decider = false }, termine)
    voeu?.let { v -> AvisDialogue(modele, p.conseil, v, { voeu = null }, termine) }
}

@Composable
private fun DecisionDialogue(modele: AppModele, conseil: ConseilClasseVue, e: EleveConseil, ferme: () -> Unit, termine: (String?) -> Unit) {
    var appreciation by remember(e.eleveId) { mutableStateOf(e.decision?.appreciation.orEmpty()) }
    var mention by remember(e.eleveId) { mutableStateOf(e.decision?.mention?.takeIf { it != "aucune" }) }
    var decision by remember(e.eleveId) { mutableStateOf(e.decision?.decisionCode?.takeIf { it != "aucune" }) }
    var avisOrientation by remember(e.eleveId) { mutableStateOf(e.decision?.avisOrientation.orEmpty()) }
    var envoi by remember(e.eleveId) { mutableStateOf(false) }
    var erreur by remember(e.eleveId) { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    val corps = ConseilClasse.corpsDecision(e.eleveId, appreciation, mention, decision, avisOrientation)
    AlertDialog(
        properties = DIALOGUE_SECURISE,
        onDismissRequest = { if (!envoi) ferme() },
        title = { Text("Décision du conseil : ${ConseilClasse.nomEleve(e)}") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                erreur?.let { Text(it, color = MaterialTheme.colorScheme.error) }
                OutlinedTextField(
                    appreciation, { appreciation = it.take(ConseilClasse.APPRECIATION_MAX) },
                    label = { Text("Appréciation du conseil") },
                    supportingText = { Text("${appreciation.length} / ${ConseilClasse.APPRECIATION_MAX}") },
                    modifier = Modifier.fillMaxWidth().testTag("conseil-appreciation"),
                )
                Text("Mention", style = MaterialTheme.typography.bodySmall)
                ConseilClasse.MENTIONS.forEach { (code, libelle) ->
                    FilterChip(selected = mention == code, onClick = { mention = if (mention == code) null else code }, label = { Text(libelle) })
                }
                Text("Décision", style = MaterialTheme.typography.bodySmall)
                ConseilClasse.DECISIONS.forEach { (code, libelle) ->
                    FilterChip(selected = decision == code, onClick = { decision = if (decision == code) null else code }, label = { Text(libelle) })
                }
                OutlinedTextField(
                    avisOrientation, { avisOrientation = it.take(ConseilClasse.AVIS_ORIENTATION_MAX) },
                    label = { Text("Avis d'orientation (facultatif)") },
                    modifier = Modifier.fillMaxWidth().testTag("conseil-orientation"),
                )
                Text("Rien n'est coché d'avance : chaque choix est celui du conseil.", style = MaterialTheme.typography.bodySmall)
            }
        },
        confirmButton = {
            TextButton(
                enabled = !envoi && corps != null,
                onClick = {
                    val b = corps ?: return@TextButton
                    envoi = true
                    erreur = null
                    portee.launch {
                        var retour: String? = null
                        var reussi = false
                        try {
                            modele.cles.executer(ConseilClasse.intentionDecision(conseil.id, e.eleveId)) { k -> modele.client!!.deciderConseil(conseil.id, b, k) }
                            reussi = true
                        } catch (x: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (x: ErreurApi.AppliTropAncienne) {
                            MiseAJour.exiger(x.message)
                        } catch (x: kotlinx.coroutines.CancellationException) {
                            throw x
                        } catch (x: Exception) {
                            retour = x.message ?: "La décision n'a pas été enregistrée."
                        }
                        envoi = false
                        if (reussi) { ferme(); termine(null) } else erreur = retour
                    }
                },
                modifier = Modifier.testTag("conseil-enregistrer"),
            ) { Text("Enregistrer") }
        },
        dismissButton = { TextButton(enabled = !envoi, onClick = ferme) { Text("Annuler") } },
    )
}

@Composable
private fun AvisDialogue(modele: AppModele, conseil: ConseilClasseVue, v: VoeuAvisVue, ferme: () -> Unit, termine: (String?) -> Unit) {
    var avis by remember(v.voeuId) { mutableStateOf(v.avis) }
    var motivation by remember(v.voeuId) { mutableStateOf(v.motivation) }
    var envoi by remember(v.voeuId) { mutableStateOf(false) }
    var erreur by remember(v.voeuId) { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    val corps = ConseilClasse.corpsAvisVoeu(v.voeuId, avis, motivation)
    AlertDialog(
        properties = DIALOGUE_SECURISE,
        onDismissRequest = { if (!envoi) ferme() },
        title = { Text("Avis sur le vœu ${v.rang} : ${v.filiereLibelle}") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                erreur?.let { Text(it, color = MaterialTheme.colorScheme.error) }
                ConseilClasse.AVIS.forEach { (code, libelle) ->
                    FilterChip(selected = avis == code, onClick = { avis = code }, label = { Text(libelle) })
                }
                OutlinedTextField(
                    motivation, { motivation = it.take(ConseilClasse.MOTIVATION_MAX) },
                    label = { Text("Motivation") },
                    modifier = Modifier.fillMaxWidth().testTag("conseil-motivation"),
                )
            }
        },
        confirmButton = {
            TextButton(
                enabled = !envoi && corps != null,
                onClick = {
                    val b = corps ?: return@TextButton
                    envoi = true
                    erreur = null
                    portee.launch {
                        var retour: String? = null
                        var reussi = false
                        try {
                            modele.cles.executer(ConseilClasse.intentionAvis(conseil.id, v.voeuId)) { k -> modele.client!!.avisVoeuConseil(conseil.id, b, k) }
                            reussi = true
                        } catch (x: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (x: ErreurApi.AppliTropAncienne) {
                            MiseAJour.exiger(x.message)
                        } catch (x: kotlinx.coroutines.CancellationException) {
                            throw x
                        } catch (x: Exception) {
                            retour = x.message ?: "L'avis n'a pas été enregistré."
                        }
                        envoi = false
                        if (reussi) { ferme(); termine(null) } else erreur = retour
                    }
                },
                modifier = Modifier.testTag("conseil-avis-enregistrer"),
            ) { Text("Enregistrer l'avis") }
        },
        dismissButton = { TextButton(enabled = !envoi, onClick = ferme) { Text("Annuler") } },
    )
}
