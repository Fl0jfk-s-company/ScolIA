package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.AgendaMobile
import fr.scolia.mobile.core.ChangementEdt
import fr.scolia.mobile.core.EdtMobile
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.SemaineEdt
import fr.scolia.mobile.core.changementsEdt
import fr.scolia.mobile.core.edtDemain
import java.time.LocalDate

val ecranEdtDemain = EcranDeclare(EdtMobile.MODULE_DEMAIN) { m, _, _ -> EcranDemain(m) }

private fun <T> frais(v: T) = Lecture(v, false, System.currentTimeMillis())

// ---------- Ma semaine ----------

/** Semaine avec ses changements. `eleveId` nul : la sienne (personnel). */
@Composable
fun MaSemaine(modele: AppModele, moi: String, eleveId: String?) {
    val lecteur = modele.lecteur!!
    var decalage by rememberSaveable { mutableIntStateOf(0) }
    val lundi = EdtMobile.lundi(LocalDate.now(), decalage)
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        if (eleveId != null) ChangementsEdt(modele, eleveId)
        // Marges resserrées : avec les marges par défaut, « Suivante » se coupait en « Suiva / nte » sur un petit écran.
        val marges = PaddingValues(horizontal = 10.dp)
        Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            OutlinedButton({ decalage-- }, Modifier.heightIn(min = 48.dp).testTag("semaine-avant"), contentPadding = marges) { Text("Précédente") }
            OutlinedButton({ decalage = 0 }, Modifier.heightIn(min = 48.dp), enabled = decalage != 0, contentPadding = marges) { Text("Cette semaine") }
            OutlinedButton({ decalage++ }, Modifier.heightIn(min = 48.dp).testTag("semaine-apres"), contentPadding = marges) { Text("Suivante") }
        }
        Chargeur("semaine-${eleveId ?: "moi"}-$lundi", modele::sessionPerdue, {
            val l = lecteur.lire(EdtMobile.cheminSemaine(lundi.toString(), eleveId), SemaineEdt.serializer())
            // Les changements ne servent qu'à signaler une salle changée : leur échec ne masque pas la semaine.
            val changements: List<ChangementEdt> = if (eleveId == null || l.horsLigne) emptyList() else try {
                modele.client!!.changementsEdt(eleveId, lundi.toString(), lundi.plusDays(6).toString())
            } catch (e: ErreurApi.NonAuthentifie) {
                throw e
            } catch (e: ErreurApi) {
                emptyList()
            }
            Lecture(l.valeur to changements, l.horsLigne, l.horodatageMs)
        }) { (semaine, changements), _ ->
            Titre("Semaine du ${AgendaMobile.titreJour(semaine.lundi)}" + (semaine.semaineAb?.let { " (semaine $it)" } ?: ""))
            val jours = EdtMobile.jours(semaine)
            if (jours.isEmpty()) Text("Aucun cours cette semaine.", Modifier.testTag("semaine-vide"))
            jours.forEach { j ->
                Text(AgendaMobile.titreJour(j), style = MaterialTheme.typography.titleMedium)
                semaine.joursFermes.firstOrNull { it.jour == j }?.let { Text("Établissement fermé : ${it.libelle}") }
                if (j in semaine.joursStage) Text("En stage : pas de cours.")
                semaine.joursAccueil.firstOrNull { it.jour == j }?.let { Text(it.libelle) }
                EdtMobile.seancesDu(semaine, j).forEach { s ->
                    val change = EdtMobile.changement(s, moi, changements)
                    Ligne(
                        EdtMobile.titreSeance(s),
                        listOfNotNull(change, EdtMobile.detailSeance(s, eleveId == null).takeIf { it.isNotBlank() }).joinToString(" · "),
                        modifier = Modifier.testTag("seance-${s.statut}"),
                    )
                }
                HorizontalDivider()
            }
        }
    }
}

// ---------- Demain ----------

@Composable
fun EcranDemain(modele: AppModele) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Demain")
        Chargeur("edt-demain", modele::sessionPerdue, { frais(client.edtDemain()) }) { t, _ ->
            Text(AgendaMobile.titreJour(t.jour), style = MaterialTheme.typography.titleMedium)
            Ligne("Intervenants absents", null, "${t.intervenantsAbsents.size}")
            Ligne("Remplacements à faire", null, "${t.remplacementsAFaire}", Modifier.testTag("demain-a-faire"))
            Ligne("Remplacements faits", null, "${t.remplacementsFaits}")
            Ligne("Salles fermées", null, "${t.sallesFermees.size}")
            Ligne("Séances à déplacer (salles fermées)", null, "${t.sallesFermees.sumOf { it.nbSeancesADeplacer }}")
            Ligne("Changements", EdtMobile.resumeChangements(t.changements))
            Titre("Séances non assurées")
            if (t.seancesNonAssurees.isEmpty()) Text("Aucune.")
            t.seancesNonAssurees.forEach {
                Ligne("${it.heureDebut.take(5)}–${it.heureFin.take(5)} · ${it.classe}", EdtMobile.raisonNonAssuree(it.raison))
            }
            Titre("Permanence attendue")
            if (t.permanences.isEmpty()) Text("Aucune.")
            t.permanences.forEach {
                Ligne("${it.heureDebut.take(5)}–${it.heureFin.take(5)}", null, "${it.effectif} élève(s)")
            }
        }
    }
}
