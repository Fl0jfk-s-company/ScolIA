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
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MODULE_PORTE_MONNAIE
import fr.scolia.mobile.core.PorteMonnaie
import fr.scolia.mobile.core.Recus
import fr.scolia.mobile.core.monPorteMonnaie

val ecranPorteMonnaie = EcranDeclare(MODULE_PORTE_MONNAIE) { m, _, _ -> EcranPorteMonnaie(m) }

/**
 * Porte-monnaie de cantine (socle 25, P9) : le solde de l'élève ou de ses enfants, avec une alerte (jamais un blocage : le repas est
 * toujours servi, R-F20). Un élève ne voit que son solde (R-P24). Lecture seule ; rien n'est mis en cache hors ligne.
 */
@Composable
fun EcranPorteMonnaie(modele: AppModele) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Porte-monnaie de cantine")
        Chargeur(0, modele::sessionPerdue, {
            Lecture(client.monPorteMonnaie(), false, System.currentTimeMillis())
        }) { liste, _ ->
            if (liste.isEmpty()) Text("Aucun porte-monnaie : la cantine n'est pas gérée ainsi pour ce compte.", Modifier.testTag("pm-vide"))
            PorteMonnaie.ordonnes(liste).forEach { p ->
                Card(Modifier.fillMaxWidth().testTag("pm-${p.eleveId}")) {
                    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(p.eleveLibelle, style = MaterialTheme.typography.titleMedium)
                        Text(Recus.euros(p.soldeCentimes), style = MaterialTheme.typography.headlineSmall)
                        Text(
                            PorteMonnaie.libelleEtat(p.etat),
                            color = if (PorteMonnaie.enAlerte(p)) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurface,
                        )
                        p.mouvements.forEach { Text(PorteMonnaie.ligne(it)) }
                    }
                }
            }
        }
    }
}
