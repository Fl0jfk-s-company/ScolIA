package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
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
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.AbsenceAnnoncee
import fr.scolia.mobile.core.AssistantIa
import fr.scolia.mobile.core.Dictee
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.PlansIa
import fr.scolia.mobile.core.arreterPlanIa
import fr.scolia.mobile.core.creerPlanIa
import fr.scolia.mobile.core.planIa
import fr.scolia.mobile.core.plansIa
import fr.scolia.mobile.core.preparerEtapeIa
import kotlinx.coroutines.launch

private fun <T> frais(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

/** Mes enchaînements en cours, et en commencer un. */
@Composable
fun PlansAssistant(modele: AppModele, ouvrir: (String) -> Unit) {
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    Titre(PlansIa.TITRE)
    Text(PlansIa.EXPLICATION, style = MaterialTheme.typography.bodySmall)
    var etapes by rememberSaveable { mutableStateOf(listOf<String>()) }
    etapes.forEachIndexed { i, c -> Text("Étape ${i + 1} : ${PlansIa.libelleAction(c)}", Modifier.testTag("ia-plan-etape-${i + 1}")) }
    val plein = etapes.size >= PlansIa.MAX
    OutlinedButton({ etapes = etapes + PlansIa.COMMANDE }, Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("ia-plan-ajouter-message"), enabled = !plein) { Text("Ajouter un message") }
    Chargeur("ia-droits-plan", modele::sessionPerdue, { frais(modele.client!!.mesDroits()) }) { d, _ ->
        if (AbsenceAnnoncee.ouverte(d)) {
            OutlinedButton({ etapes = etapes + AbsenceAnnoncee.COMMANDE }, Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("ia-plan-ajouter-absence"), enabled = !plein) { Text("Ajouter une absence annoncée") }
        }
    }
    if (etapes.isNotEmpty()) {
        OutlinedButton({ etapes = etapes.dropLast(1) }, Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("ia-plan-retirer")) { Text("Retirer la dernière étape") }
    }
    Button(
        {
            envoi = true; erreur = null
            val choisies = etapes
            portee.launch {
                val (p, e) = ecrire(modele, "ia-plan:${choisies.joinToString()}") { k -> modele.client!!.creerPlanIa(choisies, k) }
                envoi = false; erreur = e
                p?.let { etapes = emptyList(); ouvrir(it.id) }
            }
        },
        Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("ia-plan-creer"),
        enabled = !envoi && etapes.size >= PlansIa.MIN,
    ) { Text("Commencer (2 à 5 étapes)") }
    erreur?.let { Text(it, Modifier.testTag("ia-erreur"), color = MaterialTheme.colorScheme.error) }
    HorizontalDivider()
    Chargeur("ia-plans", modele::sessionPerdue, { frais(modele.client!!.plansIa()) }) { l, _ ->
        if (l.isEmpty()) Text("Aucun enchaînement en cours.")
        l.forEach { p ->
            Button({ ouvrir(p.id) }, Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("ia-plan-${p.id}")) { Text(PlansIa.avancement(p)) }
        }
    }
}

/** Un enchaînement : les étapes, la carte à confirmer ou le message à préparer. */
@Composable
fun PlanAssistant(modele: AppModele, id: String, ouvrirCarte: (String) -> Unit) {
    var version by remember { mutableIntStateOf(0) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    Titre(PlansIa.TITRE)
    Chargeur("ia-plan-$id-$version", modele::sessionPerdue, { frais(modele.client!!.planIa(id)) }) { p, _ ->
        p.etapes.forEach { e -> Ligne("Étape ${e.rang} : ${PlansIa.libelleAction(e.commandeCode)}", null, PlansIa.libelleEtape(e.etat)) }
        val courante = PlansIa.courante(p)
        if (courante == null) {
            Text("Terminé : ${PlansIa.avancement(p)}.", Modifier.testTag("ia-plan-termine"))
        } else {
            val carte = courante.brouillonId
            if (carte != null) {
                Button({ ouvrirCarte(carte) }, Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("ia-plan-carte")) { Text("Ouvrir la carte de l'étape ${courante.rang}") }
            } else if (courante.commandeCode == AbsenceAnnoncee.COMMANDE) {
                Absence(modele, id to courante.rang, ouvrirCarte)
            } else {
                PreparerEtape(modele, id, courante.rang, ouvrirCarte)
            }
            OutlinedButton(
                {
                    envoi = true; erreur = null
                    portee.launch {
                        val (_, e) = ecrire(modele, "ia-plan-arret:$id:${courante.rang}") { k -> modele.client!!.arreterPlanIa(id, courante.rang, k) }
                        envoi = false; erreur = e; version++
                    }
                },
                Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("ia-plan-arreter"),
                enabled = !envoi,
            ) { Text("Arrêter l'enchaînement") }
        }
    }
    erreur?.let { Text(it, Modifier.testTag("ia-erreur"), color = MaterialTheme.colorScheme.error) }
}

@Composable
private fun PreparerEtape(modele: AppModele, plan: String, rang: Int, ouvrirCarte: (String) -> Unit) {
    var fil by rememberSaveable(plan, rang) { mutableStateOf<String?>(null) }
    var saisie by rememberSaveable(plan, rang) { mutableStateOf("") }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    val texte = AssistantIa.texteValide(saisie)
    Text("Étape $rang : message", style = MaterialTheme.typography.titleMedium)
    Chargeur("ia-plan-fils", modele::sessionPerdue, { frais(modele.client!!.fils().filter { !it.archive }.take(30)) }) { l, _ ->
        if (l.isEmpty()) Text("Aucun fil de messagerie à répondre.")
        l.forEach { f ->
            val choisi = f.id == fil
            Ligne(f.sujet, f.eleveLabel, if (choisi) "choisi" else null, Modifier.testTag("ia-plan-fil-${f.id}"))
            if (!choisi) OutlinedButton({ fil = f.id }, Modifier.heightIn(min = 48.dp)) { Text("Répondre à ce fil") }
            HorizontalDivider()
        }
    }
    OutlinedTextField(
        saisie, { saisie = it.take(AssistantIa.TEXTE_MAX) },
        label = { Text("Votre message") }, minLines = 3,
        modifier = Modifier.fillMaxWidth().testTag("ia-plan-texte"),
    )
    BoutonDictee { saisie = Dictee.ajouter(saisie, it, AssistantIa.TEXTE_MAX) }
    Button(
        enabled = texte != null && fil != null && !envoi,
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("ia-plan-preparer"),
        onClick = {
            val f = fil ?: return@Button
            envoi = true; erreur = null
            portee.launch {
                val (carte, e) = ecrire(modele, "ia-plan-etape:$plan:$rang:$f:${texte.hashCode()}") { k -> modele.client!!.preparerEtapeIa(plan, rang, f, texte!!, k) }
                envoi = false; erreur = e
                carte?.let(ouvrirCarte)
            }
        },
    ) { Text("Préparer la carte") }
    erreur?.let { Text(it, Modifier.testTag("ia-erreur"), color = MaterialTheme.colorScheme.error) }
}
