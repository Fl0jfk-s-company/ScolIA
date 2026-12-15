package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.StructureMobile
import fr.scolia.mobile.core.calendrierEtablissement
import fr.scolia.mobile.core.mesEnseignements
import java.time.LocalDate

// Structure (socle 5), lecture seule : mes classes et mes groupes, puis les jours de fermeture à venir. Aucune gestion de
// structure sur mobile (D-003). Le serveur juge : sans le droit de lire le référentiel, la section calendrier disparaît.

private fun <T> directe(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

@Composable
fun EcranMesClasses(modele: AppModele) {
    val client = modele.client!!
    val aujourdhui = LocalDate.now()
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mes classes et mes groupes")
        Chargeur("mes-enseignements-$aujourdhui", modele::sessionPerdue, { directe(client.mesEnseignements(aujourdhui.toString())) }) { liste, _ ->
            if (liste.isEmpty()) Text("Aucun enseignement cette année.")
            liste.forEach { e ->
                Ligne(StructureMobile.titre(e), StructureMobile.detail(e))
                HorizontalDivider()
            }
        }
        Titre("Fermetures à venir")
        Chargeur("calendrier-$aujourdhui", modele::sessionPerdue, {
            directe(
                try {
                    StructureMobile.periodes(client.calendrierEtablissement(aujourdhui.toString(), aujourdhui.plusDays(StructureMobile.HORIZON_JOURS).toString()))
                } catch (e: ErreurApi.Interdit) {
                    null
                },
            )
        }) { periodes, _ ->
            when {
                periodes == null -> Text("Calendrier non disponible.")
                periodes.isEmpty() -> Text("Aucune fermeture dans les ${StructureMobile.HORIZON_JOURS} prochains jours.")
                else -> periodes.forEach { p ->
                    Ligne(p.libelle.ifBlank { StructureMobile.libelleKind(p.kind) }, StructureMobile.quand(p, ::dateFr), droite = StructureMobile.libelleKind(p.kind))
                    HorizontalDivider()
                }
            }
        }
    }
}
