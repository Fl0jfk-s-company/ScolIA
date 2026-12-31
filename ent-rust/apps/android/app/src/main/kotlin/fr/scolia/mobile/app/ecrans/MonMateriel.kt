package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MonMateriel
import fr.scolia.mobile.core.monMateriel

/** Matériel prêté à l'élève, ou aux enfants du compte famille, avec la date de retour. Lecture seule. */
@Composable
fun EcranMonMateriel(modele: AppModele) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState())) {
        Chargeur(Unit, modele::sessionPerdue, { Lecture(client.monMateriel(), false, System.currentTimeMillis()) }) { prets, _ ->
            Column {
                Titre("Mon matériel")
                if (prets.isEmpty()) Text("Aucun matériel prêté.")
                prets.forEach { p ->
                    Ligne(MonMateriel.titre(p), "${p.etiquette} · à rendre le ${dateFr(p.retourPrevu)}" + if (p.enRetard) " · en retard" else "")
                    HorizontalDivider()
                }
            }
        }
    }
}
