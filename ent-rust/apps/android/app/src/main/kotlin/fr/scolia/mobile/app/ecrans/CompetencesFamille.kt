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
import fr.scolia.mobile.core.CompetencesFamille
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MODULE_COMPETENCES
import fr.scolia.mobile.core.positionnementsEleve

/** Compétences de l'enfant (socle 22), en lecture seule : positionnements publiés, du plus récent au plus ancien. */
@Composable
fun EcranCompetences(modele: AppModele) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Compétences")
        AvecEnfants(modele, "notes") { enfant ->
            Chargeur("competences-${enfant.id}", modele::sessionPerdue, {
                Lecture(CompetencesFamille.ordonner(client.positionnementsEleve(enfant.id)), false, System.currentTimeMillis())
            }) { l, _ ->
                if (l.isEmpty()) Text("Aucun positionnement publié pour ${enfant.prenom}.", Modifier.testTag("competences-vide"))
                l.forEach { p ->
                    Ligne(p.elementLibelle, CompetencesFamille.detail(p), droite = CompetencesFamille.resultat(p), modifier = Modifier.testTag("positionnement-${p.id}"))
                    HorizontalDivider()
                }
            }
            Text(CompetencesFamille.MENTION, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

/** Écran du module (registre). */
val ecranCompetences = EcranDeclare(MODULE_COMPETENCES) { m, _, _ -> EcranCompetences(m) }
