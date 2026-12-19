package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.EnseignementEva
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.PeriodeEva
import fr.scolia.mobile.core.SuiviEvaluations
import fr.scolia.mobile.core.alertesCours
import fr.scolia.mobile.core.evaEnseignements
import fr.scolia.mobile.core.evaPeriodes
import fr.scolia.mobile.core.evaluationsNonPubliees
import java.time.LocalDate
import java.time.ZoneId

/** Déclarations des écrans « Élèves en difficulté » et « Évaluations à publier » (une ligne chacune dans [RegistreEcrans]). */
val ecranAlertesCours = EcranDeclare(SuiviEvaluations.MODULE_ALERTES) { m, _, _ -> EcranAlertesCours(m) }
val ecranEvaluationsNonPubliees = EcranDeclare(SuiviEvaluations.MODULE_NON_PUBLIEES) { m, _, _ -> EcranEvaluationsNonPubliees(m) }

// Suivi des évaluations (socle 21, V10 et V11) : lecture seule. Le serveur décide des alertes (déterministes, sans score ni
// classement) et des droits. Réglage des seuils, alertes de classe, suites humaines et statistiques : web. Aucun cache hors ligne.

private fun <T> directSuivi(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

private suspend fun <T> ouvertSinon(vide: T, lire: suspend () -> T): T =
    try { lire() } catch (e: ErreurApi.Interdit) { vide } catch (e: ErreurApi.Introuvable) { vide }

/** Cours du professeur → période → élèves sous le seuil, avec les faits qui expliquent chaque alerte. */
@Composable
fun EcranAlertesCours(modele: AppModele) {
    var cours by remember { mutableStateOf<EnseignementEva?>(null) }
    var periode by remember { mutableStateOf<PeriodeEva?>(null) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Chargeur("alertes-cours", modele::sessionPerdue, {
            directSuivi(ouvertSinon(emptyList<EnseignementEva>()) { modele.client!!.evaEnseignements() })
        }) { l, _ ->
            Titre("Mes cours")
            if (l.isEmpty()) Text("Aucun cours à afficher.")
            l.forEach { e ->
                FilterChip(
                    selected = cours?.coursId == e.coursId,
                    onClick = { cours = e; periode = null },
                    label = { Text(e.libelle) },
                    modifier = Modifier.heightIn(min = 48.dp).testTag("alertes-cours-${e.coursId}"),
                )
            }
        }
        val c = cours
        if (c != null) {
            Chargeur("alertes-periodes-${c.coursId}", modele::sessionPerdue, {
                directSuivi(ouvertSinon(emptyList<PeriodeEva>()) { modele.client!!.evaPeriodes(c.coursId) })
            }) { periodes, _ ->
                val jour = LocalDate.now(ZoneId.of("Europe/Paris")).toString()
                val choisie = periode ?: SuiviEvaluations.periodeParDefaut(periodes, jour)
                Titre("Période")
                periodes.forEach { p ->
                    FilterChip(
                        selected = choisie?.id == p.id,
                        onClick = { periode = p },
                        label = { Text(p.libelle) },
                        modifier = Modifier.heightIn(min = 48.dp).testTag("alertes-periode-${p.id}"),
                    )
                }
                if (choisie != null) AlertesVue(modele, c, choisie)
            }
        }
    }
}

@Composable
private fun AlertesVue(modele: AppModele, c: EnseignementEva, p: PeriodeEva) {
    Chargeur("alertes-${c.coursId}-${p.id}", modele::sessionPerdue, {
        directSuivi(modele.client!!.alertesCours(c.coursId, p.id))
    }) { a, _ ->
        Titre(a.coursLibelle)
        Text(SuiviEvaluations.resume(a), modifier = Modifier.testTag("alertes-resume"))
        SuiviEvaluations.elevesEnAlerte(a).forEach { e ->
            HorizontalDivider()
            Ligne(SuiviEvaluations.nomComplet(e), null, "Moy. ${SuiviEvaluations.moyenne(e.moyenneCoursM)}")
            e.alertes.forEach { al ->
                Text(al.libelle, style = MaterialTheme.typography.titleSmall)
                al.faits.forEach { f -> Text(f, style = MaterialTheme.typography.bodySmall) }
            }
        }
        if (a.mention.isNotBlank()) Text(a.mention, style = MaterialTheme.typography.bodySmall)
    }
}

/** Évaluations dont les résultats ne sont pas publiés depuis longtemps : la direction sait qui relancer (sur le web). */
@Composable
fun EcranEvaluationsNonPubliees(modele: AppModele) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Chargeur("evaluations-non-publiees", modele::sessionPerdue, {
            directSuivi(modele.client!!.evaluationsNonPubliees())
        }) { n, _ ->
            Titre("Évaluations à publier")
            Text(SuiviEvaluations.resumeNonPubliees(n), modifier = Modifier.testTag("non-publiees-resume"))
            n.evaluations.forEach { e ->
                HorizontalDivider()
                Ligne(e.titre, "${e.coursLibelle} · ${SuiviEvaluations.jour(e.dateEval)}", SuiviEvaluations.retard(e))
                Text(SuiviEvaluations.etat(e), style = MaterialTheme.typography.bodySmall)
            }
            Text("La relance des professeurs et la publication se font sur le web.", style = MaterialTheme.typography.bodySmall)
        }
    }
}
