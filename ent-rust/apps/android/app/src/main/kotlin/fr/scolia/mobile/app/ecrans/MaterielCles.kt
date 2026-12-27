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
import fr.scolia.mobile.core.MaterielCles
import fr.scolia.mobile.core.mesCles

/** Clés détenues et casier attribué au compte (socle 44, RM5). Lecture seule. */
@Composable
fun EcranMesCles(modele: AppModele) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState())) {
        Chargeur(Unit, modele::sessionPerdue, { Lecture(client.mesCles(), false, System.currentTimeMillis()) }) { m, _ ->
            Column {
                Titre("Mes clés")
                if (m.cles.isEmpty()) Text("Aucune clé à votre nom.")
                m.cles.forEach { c ->
                    Ligne("${c.libelle} (${c.etiquette})", "À rendre le ${dateFr(c.retourPrevu)}")
                    MaterielCles.detailCle(c).takeIf { it.isNotEmpty() }?.let { Text(it) }
                    HorizontalDivider()
                }
                Titre("Mon casier")
                if (m.casiers.isEmpty()) Text("Aucun casier à votre nom.")
                m.casiers.forEach { c ->
                    Ligne(
                        "Casier ${c.numero}",
                        listOfNotNull(c.lieuLibelle, MaterielCles.libelleFermeture(c.fermeture), "depuis le ${dateFr(c.du)}").joinToString(" · "),
                    )
                    HorizontalDivider()
                }
            }
        }
    }
}
