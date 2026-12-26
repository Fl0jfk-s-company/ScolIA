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
import fr.scolia.mobile.core.Attestations
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MODULE_MES_ATTESTATIONS
import fr.scolia.mobile.core.mesAttestations

val ecranAttestations = EcranDeclare(MODULE_MES_ATTESTATIONS) { m, _, _ -> EcranAttestations(m) }

/** Attestations de paiement délivrées au nom du payeur (socle 25, P10). Lecture seule, rien en cache hors ligne. */
@Composable
fun EcranAttestations(modele: AppModele) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mes attestations")
        Chargeur(0, modele::sessionPerdue, {
            Lecture(client.mesAttestations(), false, System.currentTimeMillis())
        }) { liste, _ ->
            if (liste.isEmpty()) Text("Aucune attestation n'a été délivrée à votre nom. Demandez-la à l'établissement ou sur le web.", Modifier.testTag("attestations-vide"))
            Attestations.ordonnees(liste).forEach { a ->
                Card(Modifier.fillMaxWidth().testTag("attestation-${a.numero}")) {
                    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(Attestations.titre(a), style = MaterialTheme.typography.titleMedium)
                        Text(Attestations.periode(a))
                        a.lignes.forEach { Text(Attestations.libelleLigne(it)) }
                        Attestations.alerteConformite(a)?.let { Text(it, color = MaterialTheme.colorScheme.error) }
                    }
                }
            }
        }
    }
}
