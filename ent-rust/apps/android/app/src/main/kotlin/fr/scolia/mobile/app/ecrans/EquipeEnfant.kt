package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.EquipeEnfant
import fr.scolia.mobile.core.EtatConnexion
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.Profil
import fr.scolia.mobile.core.equipeDeLEleve

/** Déclaration de l'écran « Les enseignants » (une ligne dans [RegistreEcrans]). */
val ecranEquipeEnfant = EcranDeclare(EquipeEnfant.MODULE) { m, c, _ -> EcranEquipeEnfant(m, c) }

/**
 * L'équipe d'un élève (personnels, socle 6, lot P12) : qui enseigne quoi et qui est professeur principal. Noms prévus pour les
 * familles, jamais de coordonnées ; pour écrire, la messagerie. Rien n'est gardé hors ligne.
 */
@Composable
fun EcranEquipeEnfant(modele: AppModele, c: EtatConnexion.Connecte) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Les enseignants")
        when (c.espace.profil) {
            Profil.ELEVE -> c.me.eleveId?.let { Equipe(modele, it) } ?: Text("Compte élève non lié.")
            else -> AvecEnfants(modele) { e -> Equipe(modele, e.id) }
        }
    }
}

@Composable
private fun Equipe(modele: AppModele, eleveId: String) {
    val client = modele.client!!
    Chargeur("equipe-$eleveId", modele::sessionPerdue, { Lecture(client.equipeDeLEleve(eleveId), false, System.currentTimeMillis()) }) { e, _ ->
        if (e.membres.isEmpty()) Text(EquipeEnfant.VIDE, modifier = Modifier.testTag("equipe-vide"))
        EquipeEnfant.trier(e.membres).forEach { m ->
            Ligne(EquipeEnfant.nom(m), EquipeEnfant.roles(m), modifier = Modifier.testTag("equipe-${m.agentId}"))
            HorizontalDivider()
        }
    }
}
