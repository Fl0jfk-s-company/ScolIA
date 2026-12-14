package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.DispensesPresence
import fr.scolia.mobile.core.DispensesPresenceModule
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.dispensesPresenceFamille

/** Déclaration de l'écran du module « Dispenses de présence » (une ligne dans [RegistreEcrans]). */
val ecranDispensesPresence = EcranDeclare(DispensesPresenceModule.DISPENSES_PRESENCE) { m, _, _ -> EcranDispensesPresence(m) }

/**
 * Dispenses de présence (socle 12, AS8), lecture seule : pour chaque enfant, les dispenses décidées par l'établissement.
 * Aucune donnée de santé ; la demande d'une dispense se fait sur le web.
 */
@Composable
fun EcranDispensesPresence(modele: AppModele) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Dispenses de présence")
        Text(DispensesPresence.RAPPEL, style = MaterialTheme.typography.bodySmall)
        Chargeur(0, modele::sessionPerdue, { Lecture(client.mesEnfants(), false, System.currentTimeMillis()) }) { enfants, _ ->
            if (enfants.isEmpty()) Text("Aucun enfant n'est rattaché à votre compte.", Modifier.testTag("dispenses-aucun-enfant"))
            enfants.forEach { enfant ->
                Chargeur(enfant.id, modele::sessionPerdue, { Lecture(client.dispensesPresenceFamille(enfant.id), false, System.currentTimeMillis()) }) { liste, _ ->
                    Text("${enfant.prenom}", style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 8.dp))
                    val lignes = DispensesPresence.tri(liste)
                    if (lignes.isEmpty()) {
                        Text(DispensesPresence.MESSAGE_VIDE, Modifier.testTag("dispenses-vide-${enfant.id}"))
                    } else {
                        lignes.forEach { d -> Card(Modifier.fillMaxWidth()) { Text(DispensesPresence.ligne(d), Modifier.padding(16.dp)) } }
                    }
                }
            }
        }
    }
}
