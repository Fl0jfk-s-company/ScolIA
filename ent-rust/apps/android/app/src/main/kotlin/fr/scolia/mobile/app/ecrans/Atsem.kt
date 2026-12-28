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
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.Atsem
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.classesAtsem

// Premier degré (socle 50, L35) : « Ma classe » de l'ATSEM. Lecture seule : prénoms et noms des élèves de ses classes, rien d'autre.
// Aucun droit ajouté par l'appli ; lecture à chaque ouverture auprès du serveur (jamais le cache hors ligne), contenu jamais journalisé.

val ecranAtsem = EcranDeclare(Atsem.MODULE) { m, _, _ -> EcranAtsem(m) }

@Composable
fun EcranAtsem(modele: AppModele) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Ma classe")
        Chargeur("atsem-classes", modele::sessionPerdue, {
            val l = try {
                Atsem.ordonnees(modele.client!!.classesAtsem())
            } catch (e: ErreurApi.Interdit) {
                emptyList() // le serveur refuse une personne non affectée comme ATSEM aujourd'hui : « aucune classe »
            }
            Lecture(l, false, System.currentTimeMillis())
        }) { classes, _ ->
            when {
                classes == null -> Text(Atsem.INDISPONIBLE)
                classes.isEmpty() -> Text(Atsem.AUCUNE_CLASSE)
                else -> {
                    Text(Atsem.RAPPEL, style = MaterialTheme.typography.bodySmall)
                    classes.forEach { c ->
                        Text(c.libelle, style = MaterialTheme.typography.titleMedium)
                        Text(Atsem.resume(c), style = MaterialTheme.typography.bodySmall)
                        c.eleves.forEach { e -> Text(Atsem.nomComplet(e), style = MaterialTheme.typography.bodyLarge) }
                        HorizontalDivider()
                    }
                }
            }
        }
    }
}
