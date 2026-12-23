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
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MesMissions
import fr.scolia.mobile.core.MissionMoi
import fr.scolia.mobile.core.PouvoirSignature
import fr.scolia.mobile.core.mesMissions
import fr.scolia.mobile.core.mesPouvoirsSignature

/** Déclaration de l'écran « Missions et signatures » (une ligne dans [RegistreEcrans]). */
val ecranMesMissions = EcranDeclare(MesMissions.MODULE) { m, _, _ -> EcranMesMissions(m) }

// Mes missions et mes pouvoirs de signature (personnels, socle 6, P4 et P6) : lecture de ce qui concerne l'agent connecté.
// Nommer une mission, déléguer, organiser un intérim et révoquer restent sur le web. Aucun cache hors ligne.

private fun <T> directMissions(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

private suspend fun <T> ouvertSinon(vide: T, lire: suspend () -> T): T =
    try { lire() } catch (e: ErreurApi.Interdit) { vide } catch (e: ErreurApi.Introuvable) { vide }

@Composable
fun EcranMesMissions(modele: AppModele) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Chargeur("mes-missions", modele::sessionPerdue, {
            directMissions(ouvertSinon(emptyList<MissionMoi>()) { modele.client!!.mesMissions() })
        }) { l, _ ->
            Titre("Mes missions")
            val m = MesMissions.triMissions(l)
            if (m.isEmpty()) Text("Aucune mission.", modifier = Modifier.testTag("missions-vide"))
            m.forEach { x ->
                HorizontalDivider()
                Ligne(x.typeLibelle, MesMissions.ligneMission(x), MesMissions.etatMission(x))
                if (!x.droitsAppliques) Text("Aucun droit n'est rattaché à cette mission.", style = MaterialTheme.typography.bodySmall)
            }
        }
        Chargeur("mes-pouvoirs-signature", modele::sessionPerdue, {
            directMissions(ouvertSinon(emptyList<PouvoirSignature>()) { modele.client!!.mesPouvoirsSignature() })
        }) { l, _ ->
            Titre("Mes pouvoirs de signature")
            val p = MesMissions.triPouvoirs(l)
            if (p.isEmpty()) Text("Aucun pouvoir de signature.", modifier = Modifier.testTag("pouvoirs-vide"))
            p.forEach { x ->
                HorizontalDivider()
                Ligne(MesMissions.origineSignature(x.origine), "${MesMissions.documents(x)} · ${MesMissions.periode(x.du, x.au)}", MesMissions.etatPouvoir(x))
                x.formule?.takeIf { it.isNotBlank() }?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
            }
        }
        Text("Les nominations, délégations et intérims se gèrent sur le web.", style = MaterialTheme.typography.bodySmall)
    }
}
