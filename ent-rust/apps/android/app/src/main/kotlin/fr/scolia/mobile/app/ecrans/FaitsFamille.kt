package fr.scolia.mobile.app.ecrans

import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.EnfantFamille
import fr.scolia.mobile.core.FaitsFamille
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.faitsFamille

/** Faits concernant l'enfant (discipline D11), lecture seule : texte rédigé pour la famille et suite, jamais le texte interne. */
@Composable
fun SectionFaitsFamille(modele: AppModele, enfant: EnfantFamille) {
    val client = modele.client!!
    Titre("Faits signalés")
    Chargeur("faits-${enfant.id}", modele::sessionPerdue, {
        Lecture(FaitsFamille.ordonner(client.faitsFamille(enfant.id)), false, System.currentTimeMillis())
    }) { l, _ ->
        if (l.isEmpty()) Text("Aucun fait signalé pour ${enfant.prenom}.", Modifier.testTag("faits-vide"))
        l.forEach { f ->
            Ligne(FaitsFamille.titre(f), FaitsFamille.detail(f), modifier = Modifier.testTag("fait-${f.incidentId}"))
            FaitsFamille.complements(f).forEach { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }
            HorizontalDivider()
        }
        Text(FaitsFamille.MENTION, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}
