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
import fr.scolia.mobile.core.MODULE_MES_RECUS
import fr.scolia.mobile.core.Recus
import fr.scolia.mobile.core.mesRecus

val ecranRecus = EcranDeclare(MODULE_MES_RECUS) { m, _, _ -> EcranRecus(m) }

/**
 * Reçus et quittances (socle 25, P1d) : la famille relit les pièces des paiements reçus sur ses comptes. Lecture seule ;
 * le serveur ne renvoie que les comptes dont la personne est payeuse. Rien n'est mis en cache hors ligne (pièces financières).
 */
@Composable
fun EcranRecus(modele: AppModele) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mes reçus et quittances")
        Chargeur(0, modele::sessionPerdue, {
            Lecture(client.mesRecus(), false, System.currentTimeMillis())
        }) { liste, _ ->
            if (liste.isEmpty()) Text("Aucun paiement n'a encore été enregistré sur vos comptes.", Modifier.testTag("recus-vide"))
            Recus.ordonnes(liste).forEach { r ->
                Card(Modifier.fillMaxWidth().testTag("recu-${r.numero}")) {
                    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(Recus.titre(r), style = MaterialTheme.typography.titleMedium)
                        Text(Recus.sousTitre(r))
                        r.lignes.forEach { Text(Recus.libelleLigne(it)) }
                        Recus.alerteConformite(r)?.let { Text(it, color = MaterialTheme.colorScheme.error) }
                    }
                }
            }
        }
    }
}
