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
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MODULE_SORTIES
import fr.scolia.mobile.core.Sorties
import fr.scolia.mobile.core.sortiesFamille

/**
 * Sorties et voyages (socle 42), en lecture seule : dates, destination, point de rendez-vous et situation de chaque
 * enfant inscrit. L'inscription, les autorisations et les paiements se font sur le web. Rien en cache hors ligne.
 */
@Composable
fun EcranSorties(modele: AppModele) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Sorties et voyages")
        Chargeur("sorties-famille", modele::sessionPerdue, {
            Lecture(Sorties.ordonner(client.sortiesFamille()), false, System.currentTimeMillis())
        }) { sorties, _ ->
            if (sorties.isEmpty()) Text("Aucune sortie ni voyage à venir.", Modifier.testTag("sorties-vide"))
            sorties.forEach { s ->
                Ligne(Sorties.titre(s), Sorties.detail(s), modifier = Modifier.testTag("sortie-${s.sortieId}-${s.enfantPrenom}"))
                Sorties.complements(s).forEach {
                    Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                HorizontalDivider()
            }
        }
        Text(Sorties.MENTION_WEB, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** Écran du module (registre). */
val ecranSorties = EcranDeclare(MODULE_SORTIES) { m, _, _ -> EcranSorties(m) }
