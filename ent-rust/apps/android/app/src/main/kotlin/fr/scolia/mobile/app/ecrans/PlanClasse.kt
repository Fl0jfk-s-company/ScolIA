package fr.scolia.mobile.app.ecrans

import androidx.activity.compose.BackHandler
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.CoursPlan
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.PlanClasse
import fr.scolia.mobile.core.PlanClasseRegles
import fr.scolia.mobile.core.coursDuPlan
import fr.scolia.mobile.core.enregistrerPlanClasse
import fr.scolia.mobile.core.planClasse
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Plan de classe » (une ligne dans [RegistreEcrans]). */
val ecranPlanClasse = EcranDeclare(PlanClasseRegles.MODULE) { m, _, _ -> EcranPlanClasse(m) }

/** Plan de classe (N5) : on touche un élève puis la place voulue. La taille de la grille se règle sur le web. */
@Composable
fun EcranPlanClasse(modele: AppModele) {
    val client = modele.client!!
    var cours by remember { mutableStateOf<CoursPlan?>(null) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Plan de classe")
        val c = cours
        if (c == null) {
            Chargeur("plan-cours", modele::sessionPerdue, { Lecture(client.coursDuPlan(), false, System.currentTimeMillis()) }) { l, _ ->
                if (l.isEmpty()) Text("Aucun cours aujourd'hui.")
                l.forEach { x ->
                    OutlinedButton(onClick = { cours = x }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("cours-${x.coursId}")) {
                        Text("${x.libelle} (${x.cible})")
                    }
                }
            }
        } else {
            BackHandler { cours = null }
            TextButton(onClick = { cours = null }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Autres cours") }
            Chargeur("plan-${c.coursId}", modele::sessionPerdue, { Lecture(client.planClasse(c.coursId), false, System.currentTimeMillis()) }) { p, _ ->
                GrillePlan(modele, p)
            }
        }
    }
}

@Composable
private fun GrillePlan(modele: AppModele, depart: PlanClasse) {
    var enregistre by remember(depart) { mutableStateOf(depart) }
    var plan by remember(depart) { mutableStateOf(depart) }
    var choisi by remember(depart) { mutableStateOf<String?>(null) }
    var info by remember { mutableStateOf<String?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var occupe by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()

    fun toucher(rang: Int, colonne: Int) {
        if (!plan.modifiable) return
        val eleve = choisi
        if (eleve == null) {
            choisi = PlanClasseRegles.occupant(plan, rang, colonne)
        } else {
            plan = PlanClasseRegles.deplacer(plan, eleve, rang, colonne)
            choisi = null
            info = null
        }
    }

    fun enregistrer() {
        occupe = true
        erreur = null
        info = null
        portee.launch {
            try {
                val corps = PlanClasseRegles.corps(plan)
                val recu = modele.cles.executer(PlanClasseRegles.intention(plan)) { k -> modele.client!!.enregistrerPlanClasse(plan.coursId, corps, k) }
                enregistre = recu
                plan = recu
                info = "Plan enregistré."
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                erreur = e.message ?: "L'opération n'a pas abouti."
            } finally {
                occupe = false
            }
        }
    }

    Text("${plan.libelle} (${plan.cible})", style = MaterialTheme.typography.titleMedium)
    if (!plan.modifiable) Text("Lecture seule.")
    Text("Tableau", style = MaterialTheme.typography.labelMedium)
    HorizontalDivider()
    Column(Modifier.horizontalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        for (rang in 1..plan.rangees) {
            Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                for (colonne in 1..plan.colonnes) {
                    val occupant = PlanClasseRegles.occupant(plan, rang, colonne)
                    val nom = occupant?.let { PlanClasseRegles.nom(plan, it) } ?: ""
                    // Prénom et nom sur deux lignes, marges réduites : sinon les noms se coupent au milieu des mots.
                    val etiquette = plan.eleves.firstOrNull { it.id == occupant }?.let { "${it.prenom}\n${it.nom}" } ?: ""
                    val description = "Rang $rang, place $colonne : ${nom.ifEmpty { "libre" }}" +
                        if (occupant != null && occupant == choisi) ", choisi" else ""
                    val bouton = Modifier.width(120.dp).heightIn(min = 64.dp).testTag("place-$rang-$colonne")
                        .semantics { contentDescription = description }
                    if (occupant != null && occupant == choisi) {
                        Button(onClick = { toucher(rang, colonne) }, modifier = bouton, shape = forme, contentPadding = marges) { NomPlace(etiquette) }
                    } else {
                        OutlinedButton(onClick = { toucher(rang, colonne) }, enabled = plan.modifiable, modifier = bouton, shape = forme, contentPadding = marges) { NomPlace(etiquette) }
                    }
                }
            }
        }
    }
    val restants = PlanClasseRegles.sansPlace(plan)
    if (restants.isNotEmpty()) {
        Titre("Élèves sans place")
        restants.forEach { e ->
            val libelle = "${e.prenom} ${e.nom}"
            if (e.id == choisi) {
                Button(onClick = { choisi = null }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text(libelle) }
            } else {
                OutlinedButton(onClick = { choisi = e.id }, enabled = plan.modifiable, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text(libelle) }
            }
        }
    }
    info?.let { Text(it, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite }) }
    erreur?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite }) }
    if (plan.modifiable) {
        Button(
            enabled = !occupe && plan.places != enregistre.places,
            onClick = { enregistrer() },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("plan-enregistrer"),
        ) { Text("Enregistrer") }
    }
}

private val forme = RoundedCornerShape(8.dp)
private val marges = PaddingValues(4.dp)

@Composable
private fun NomPlace(etiquette: String) {
    Text(etiquette, style = MaterialTheme.typography.bodySmall, textAlign = TextAlign.Center)
}
