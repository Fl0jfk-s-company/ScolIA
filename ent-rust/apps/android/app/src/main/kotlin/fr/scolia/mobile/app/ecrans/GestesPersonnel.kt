package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.GestesPersonnel
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.RemarqueRepas
import fr.scolia.mobile.core.dateHeureParis
import fr.scolia.mobile.core.faitsAccueil
import fr.scolia.mobile.core.heuresPeriscolaire
import fr.scolia.mobile.core.informerFamillePassage
import fr.scolia.mobile.core.noterRemarqueRepas
import fr.scolia.mobile.core.noterSuiteRemarque
import fr.scolia.mobile.core.passagesDuJour
import fr.scolia.mobile.core.remarquesRepas
import fr.scolia.mobile.core.sortiesAnticipees
import java.time.LocalDate

val ecranSortiesAnticipees = EcranDeclare(GestesPersonnel.MODULE_SORTIES) { m, _, _ -> EcranSortiesAnticipees(m) }
val ecranHeuresPeriscolaire = EcranDeclare(GestesPersonnel.MODULE_HEURES) { m, _, _ -> EcranHeuresPeriscolaire(m) }
val ecranRemarquesRepas = EcranDeclare(GestesPersonnel.MODULE_REMARQUES) { m, _, _ -> EcranRemarquesRepas(m) }

private fun <T> lu(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

private suspend fun <T> siOuvert(lire: suspend () -> T): T? = try {
    lire()
} catch (e: ErreurApi.Interdit) {
    null
} catch (e: ErreurApi.Introuvable) {
    null
}

@Composable
fun EcranSortiesAnticipees(modele: AppModele) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Sorties anticipées du jour")
        Chargeur("sorties-anticipees", modele::sessionPerdue, { lu(siOuvert { modele.client!!.sortiesAnticipees() }) }) { l, _ ->
            Column {
                if (l == null) Text("Information non disponible.")
                else if (l.isEmpty()) Text("Aucune journée écourtée aujourd'hui.")
                else l.forEach { Ligne(it.eleve, GestesPersonnel.detailSortie(it), it.motif) }
            }
        }
    }
}

@Composable
fun EcranHeuresPeriscolaire(modele: AppModele) {
    val jour = LocalDate.now()
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Heures de périscolaire depuis septembre")
        Chargeur("heures-periscolaire", modele::sessionPerdue, {
            lu(siOuvert { modele.client!!.heuresPeriscolaire(GestesPersonnel.debutAnnee(jour).toString(), jour.toString()) })
        }) { l, _ ->
            Column {
                if (l == null) Text("Information non disponible.")
                else if (l.isEmpty()) Text("Aucune séance tenue depuis septembre.")
                else l.forEach { Ligne(it.nom, GestesPersonnel.detailHeures(it)) }
            }
        }
    }
}

@Composable
fun EcranRemarquesRepas(modele: AppModele) {
    var version by remember { mutableIntStateOf(0) }
    var nature by remember { mutableStateOf("plainte") }
    var texte by remember { mutableStateOf("") }
    val jour = LocalDate.now()
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Remarques sur les repas")
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            listOf("plainte", "proposition").forEach { n ->
                val m = Modifier.heightIn(min = 48.dp).testTag("remarque-$n")
                if (n == nature) Button(onClick = {}, modifier = m) { Text(GestesPersonnel.libelleNature(n)) }
                else OutlinedButton(onClick = { nature = n }, modifier = m) { Text(GestesPersonnel.libelleNature(n)) }
            }
        }
        OutlinedTextField(texte, { texte = it.take(500) }, label = { Text("Remarque entendue") }, modifier = Modifier.fillMaxWidth().testTag("remarque-texte"))
        GestesPersonnel.remarque(nature, texte)?.let { b ->
            BoutonEnvoi(modele, "remarque-noter", "Noter", GestesPersonnel.intentionRemarque(b), "Remarque notée.") { k ->
                modele.client!!.noterRemarqueRepas(b, k)
                texte = ""
                version++
            }
        }
        Chargeur("remarques-repas-$version", modele::sessionPerdue, {
            lu(siOuvert { modele.client!!.remarquesRepas(jour.minusDays(183).toString(), jour.toString()) })
        }) { l, _ ->
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (l == null) Text("Information non disponible.")
                else l.forEach { r -> Remarque(modele, r) { version++ } }
            }
        }
    }
}

@Composable
private fun Remarque(modele: AppModele, r: RemarqueRepas, fait: () -> Unit) {
    var suite by remember(r.id) { mutableStateOf(r.suite ?: "") }
    Ligne(GestesPersonnel.libelleNature(r.nature) + " du " + dateFr(r.jour), r.texte)
    OutlinedTextField(suite, { suite = it.take(500) }, label = { Text("Suite donnée") }, modifier = Modifier.fillMaxWidth().testTag("suite-${r.id}"))
    if (suite.trim() != (r.suite ?: "")) {
        BoutonEnvoi(modele, "suite-envoi-${r.id}", "Enregistrer la suite", GestesPersonnel.intentionSuite(r.id, suite), "Suite enregistrée.") { k ->
            modele.client!!.noterSuiteRemarque(r.id, suite, k)
            fait()
        }
    }
    HorizontalDivider()
}

/** Fiche élève : rien n'apparaît sans le droit ou sans fait noté. */
@Composable
fun FaitsAccueilDeLEleve(modele: AppModele, eleveId: String) {
    Chargeur("faits-accueil-$eleveId", modele::sessionPerdue, { lu(siOuvert { modele.client!!.faitsAccueil(eleveId) }.orEmpty()) }) { faits, _ ->
        Column {
            if (faits.isNotEmpty()) Titre("Faits notés à l'accueil")
            faits.forEach { Ligne(dateHeureParis(it.survenuLe), it.texte ?: "(texte effacé)") }
        }
    }
}

/** Les passages du jour et l'avis à la famille, sans détail médical. */
@Composable
fun PassagesDuJour(modele: AppModele) {
    var version by remember { mutableIntStateOf(0) }
    // Gardé hors du chargeur : la liste se relit après l'avis et la ligne perd son bouton.
    var compteRendu by remember { mutableStateOf<String?>(null) }
    Chargeur("passages-$version", modele::sessionPerdue, { lu(siOuvert { modele.client!!.passagesDuJour(LocalDate.now().toString()) }) }) { l, _ ->
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (l == null) Text("Information non disponible.")
            else if (l.isEmpty()) Text("Aucun passage aujourd'hui.")
            compteRendu?.let { Text(it, Modifier.semantics { liveRegion = LiveRegionMode.Polite }.testTag("avis-compte-rendu")) }
            l?.forEach { p ->
                Ligne("${p.prenom} ${p.nom}", listOfNotNull(p.classe, p.heureArrivee?.take(5)).joinToString(", "), GestesPersonnel.libelleInformation(p))
                if (GestesPersonnel.peutInformer(p)) {
                    BoutonEnvoi(modele, "informer-${p.id}", "Informer la famille", GestesPersonnel.intentionInformer(p.id), "Demande traitée.") { k ->
                        compteRendu = "${p.prenom} ${p.nom} : " + GestesPersonnel.compteRenduAvis(modele.client!!.informerFamillePassage(p.id, k))
                        version++
                    }
                }
                HorizontalDivider()
            }
        }
    }
}
