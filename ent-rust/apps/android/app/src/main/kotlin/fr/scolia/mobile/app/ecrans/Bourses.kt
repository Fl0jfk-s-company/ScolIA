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
import fr.scolia.mobile.core.Bourses
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MODULE_BOURSES
import fr.scolia.mobile.core.mesAides
import fr.scolia.mobile.core.mesBourses

val ecranBourses = EcranDeclare(MODULE_BOURSES) { m, _, _ -> EcranBourses(m) }

/**
 * Bourses et aides (socle 26) : décisions de bourse, primes et aides locales des enfants, en lecture seule. Le serveur ne
 * montre que ce que la famille a le droit de lire (jamais un autre foyer, jamais le motif libre). Rien en cache hors ligne.
 */
@Composable
fun EcranBourses(modele: AppModele) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Bourses")
        Chargeur(0, modele::sessionPerdue, {
            Lecture(client.mesBourses() to client.mesAides(), false, System.currentTimeMillis())
        }) { (dossiers, aides), _ ->
            if (Bourses.vide(dossiers, aides)) {
                Text("Aucune bourse ni aide pour vos enfants. Le secrétariat saisit les dossiers déposés.", Modifier.testTag("bourses-vide"))
            }
            dossiers.forEach { d ->
                Card(Modifier.fillMaxWidth().testTag("bourse-${d.id}")) {
                    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text("${d.elevePrenom} ${d.eleveNom} — ${d.anneeScolaire}", style = MaterialTheme.typography.titleMedium)
                        Text("${d.campagneLibelle} : ${d.statutLibelle}")
                        Bourses.lignes(d).forEach { Text(it, color = MaterialTheme.colorScheme.onSurfaceVariant) }
                    }
                }
            }
            if (aides.primes.isNotEmpty() || aides.aidesLocales.isNotEmpty()) {
                Text("Primes et aides locales", style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 8.dp))
                aides.primes.forEach { Text(Bourses.libellePrime(it)) }
                aides.aidesLocales.forEach { Text(Bourses.libelleAide(it)) }
            }
        }
    }
}
