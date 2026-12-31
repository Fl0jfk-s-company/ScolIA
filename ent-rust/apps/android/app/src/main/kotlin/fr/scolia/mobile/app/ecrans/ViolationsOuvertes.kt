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
import fr.scolia.mobile.core.ViolationsOuvertes
import fr.scolia.mobile.core.violationsOuvertes

/** Déclaration de l'écran « Violations de données » (une ligne dans [RegistreEcrans]). */
val ecranViolationsOuvertes = EcranDeclare(ViolationsOuvertes.MODULE) { m, _, _ -> EcranViolationsOuvertes(m) }

// Direction et référents (socle 27, §18.3) : les violations ouvertes et leur horloge de 72 h, en lecture. Le reste sur le web.

@Composable
fun EcranViolationsOuvertes(modele: AppModele) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Violations de données")
        Text(ViolationsOuvertes.MENTION, style = MaterialTheme.typography.bodySmall)
        Chargeur("violations-ouvertes", modele::sessionPerdue, {
            Lecture(ViolationsOuvertes.ouvertes(modele.client!!.violationsOuvertes()), false, System.currentTimeMillis())
        }) { violations, _ ->
            if (violations.isEmpty()) Text(ViolationsOuvertes.AUCUNE, Modifier.testTag("violations-vide"))
            violations.forEach { v ->
                Card(Modifier.fillMaxWidth().testTag("violation-${v.id}")) {
                    Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(ViolationsOuvertes.titre(v), style = MaterialTheme.typography.titleSmall)
                        Text(
                            ViolationsOuvertes.horloge(v),
                            color = if (ViolationsOuvertes.urgent(v)) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurface,
                        )
                        Text(ViolationsOuvertes.detail(v), style = MaterialTheme.typography.bodySmall)
                    }
                }
            }
        }
    }
}
