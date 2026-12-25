package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.DisciplineFamille
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MODULE_DISCIPLINE_FAMILLE
import fr.scolia.mobile.core.proceduresFamille
import fr.scolia.mobile.core.punitionsFamille
import fr.scolia.mobile.core.suivisFamille

/**
 * Vie scolaire de l'enfant (socle 20), en lecture seule : punitions et retenues, procédures disciplinaires, suivis
 * éducatifs. Contester, déposer des observations et signer se font sur le web. Rien en cache hors ligne.
 */
@Composable
fun EcranDisciplineFamille(modele: AppModele) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Vie scolaire de l'enfant")
        AvecEnfants(modele) { enfant ->
            if (!DisciplineFamille.peutLire(enfant)) {
                Text(DisciplineFamille.SANS_DROIT, Modifier.testTag("discipline-sans-droit"))
                return@AvecEnfants
            }
            Titre("Punitions et retenues")
            Chargeur("punitions-${enfant.id}", modele::sessionPerdue, {
                Lecture(DisciplineFamille.ordonnerPunitions(client.punitionsFamille(enfant.id)), false, System.currentTimeMillis())
            }) { l, _ ->
                if (l.isEmpty()) Text("Aucune punition pour ${enfant.prenom}.", Modifier.testTag("punitions-vide"))
                l.forEach { p ->
                    Ligne(p.typeLibelle, DisciplineFamille.detailPunition(p), modifier = Modifier.testTag("punition-${p.id}"))
                    DisciplineFamille.complementsPunition(p).forEach { Detail(it) }
                    HorizontalDivider()
                }
            }

            SectionFaitsFamille(modele, enfant)

            Titre("Procédures disciplinaires")
            Chargeur("procedures-${enfant.id}", modele::sessionPerdue, {
                Lecture(client.proceduresFamille(enfant.id), false, System.currentTimeMillis())
            }) { l, _ ->
                if (l.isEmpty()) Text("Aucune procédure pour ${enfant.prenom}.", Modifier.testTag("procedures-vide"))
                l.forEach { p ->
                    Ligne("Procédure disciplinaire", DisciplineFamille.detailProcedure(p), modifier = Modifier.testTag("procedure-${p.id}"))
                    DisciplineFamille.complementsProcedure(p).forEach { Detail(it) }
                    HorizontalDivider()
                }
            }

            Titre("Suivis éducatifs")
            Chargeur("suivis-${enfant.id}", modele::sessionPerdue, {
                Lecture(DisciplineFamille.ordonnerSuivis(client.suivisFamille(enfant.id)), false, System.currentTimeMillis())
            }) { l, _ ->
                if (l.isEmpty()) Text("Aucun suivi pour ${enfant.prenom}.", Modifier.testTag("suivis-vide"))
                l.forEach { s ->
                    Ligne(DisciplineFamille.lisible(s.motif), DisciplineFamille.detailSuivi(s), modifier = Modifier.testTag("suivi-${s.numero}"))
                    s.entrees.forEach { Detail(DisciplineFamille.ligneEntree(it)) }
                    HorizontalDivider()
                }
            }
            Text(DisciplineFamille.MENTION_WEB, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

@Composable
private fun Detail(texte: String) {
    Text(texte, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
}

/** Écran du module (registre). */
val ecranDisciplineFamille = EcranDeclare(MODULE_DISCIPLINE_FAMILLE) { m, _, _ -> EcranDisciplineFamille(m) }
