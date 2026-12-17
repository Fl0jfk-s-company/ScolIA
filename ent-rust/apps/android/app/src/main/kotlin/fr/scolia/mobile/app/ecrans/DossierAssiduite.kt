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
import fr.scolia.mobile.core.DossierAssiduite
import fr.scolia.mobile.core.DossierAssiduiteModule
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.dossierAssiduiteFamille

/** Déclaration de l'écran du module « Dossier d'assiduité » (une ligne dans [RegistreEcrans]). */
val ecranDossierAssiduite = EcranDeclare(DossierAssiduiteModule.DOSSIER_ASSIDUITE) { m, _, _ -> EcranDossierAssiduite(m) }

/**
 * Dossier d'assiduité (socle 12, AS9b), lecture seule : pour chaque enfant, les entretiens, engagements et suites que la
 * vie scolaire a ouverts à la famille. Le serveur ne renvoie ni note interne ni nom d'auteur.
 */
@Composable
fun EcranDossierAssiduite(modele: AppModele) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Dossier d'assiduité")
        Chargeur(0, modele::sessionPerdue, { Lecture(client.mesEnfants(), false, System.currentTimeMillis()) }) { enfants, _ ->
            if (enfants.isEmpty()) Text("Aucun enfant n'est rattaché à votre compte.", Modifier.testTag("dossier-assiduite-aucun-enfant"))
            enfants.forEach { enfant ->
                Chargeur(enfant.id, modele::sessionPerdue, { Lecture(client.dossierAssiduiteFamille(enfant.id), false, System.currentTimeMillis()) }) { dossier, _ ->
                    Text(DossierAssiduite.titre(dossier), style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 8.dp))
                    val lignes = DossierAssiduite.chronologie(dossier)
                    if (lignes.isEmpty()) {
                        Text(DossierAssiduite.MESSAGE_VIDE, Modifier.testTag("dossier-assiduite-vide-${enfant.id}"))
                    } else {
                        lignes.forEach { e ->
                            Card(Modifier.fillMaxWidth()) {
                                Text(DossierAssiduite.ligne(e), Modifier.padding(16.dp))
                            }
                        }
                    }
                }
            }
        }
    }
}
