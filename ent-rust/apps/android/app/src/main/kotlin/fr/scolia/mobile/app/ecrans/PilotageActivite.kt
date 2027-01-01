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
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.PilotageActivite
import fr.scolia.mobile.core.PilotageChiffres
import fr.scolia.mobile.core.activiteCollective
import fr.scolia.mobile.core.monActivite
import fr.scolia.mobile.core.publicationsChiffres

/** Déclarations des écrans « Mon activité » et « L'établissement en chiffres » (une ligne chacune dans [RegistreEcrans]). */
val ecranPilotageActivite = EcranDeclare(PilotageActivite.MODULE) { m, _, _ -> EcranPilotageActivite(m) }
val ecranPilotageChiffres = EcranDeclare(PilotageChiffres.MODULE) { m, _, _ -> EcranPilotageChiffres(m) }

// Lecture seule. Le serveur compte et applique les droits ; l'appli n'additionne, ne compare et ne masque rien. Rien hors ligne.

@Composable
fun EcranPilotageActivite(modele: AppModele) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mon activité")
        Text(PilotageActivite.MENTION, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Chargeur("pilotage-mon-activite", modele::sessionPerdue, {
            Lecture(modele.client!!.monActivite(), false, System.currentTimeMillis())
        }) { activite, _ ->
            PilotageActivite.lignes(activite).forEach { (libelle, phrase) ->
                Text(libelle, style = MaterialTheme.typography.labelMedium)
                Text(phrase, Modifier.testTag("pilotage-activite-$libelle"))
                HorizontalDivider()
            }
        }
        Titre("Indicateurs collectifs des personnels")
        Chargeur("pilotage-activite-collective", modele::sessionPerdue, {
            Lecture(modele.client!!.activiteCollective(), false, System.currentTimeMillis())
        }) { liste, _ ->
            liste.forEach { a ->
                Text("${a.indicateur.libelle} : ${PilotageActivite.etat(a.indicateur).lowercase()}", Modifier.testTag("pilotage-collectif-${a.indicateur.code}"))
                a.valeurs?.forEach { Text(PilotageActivite.ligne(it), style = MaterialTheme.typography.bodySmall) }
                HorizontalDivider()
            }
        }
    }
}

@Composable
fun EcranPilotageChiffres(modele: AppModele) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("L'établissement en chiffres")
        Chargeur("pilotage-publications", modele::sessionPerdue, {
            Lecture(modele.client!!.publicationsChiffres(), false, System.currentTimeMillis())
        }) { pages, _ ->
            if (pages.isEmpty()) {
                Text(PilotageChiffres.VIDE, Modifier.testTag("pilotage-chiffres-vide"))
            } else {
                pages.forEach { p ->
                    Titre(p.titre)
                    Text(PilotageChiffres.entete(p), style = MaterialTheme.typography.bodySmall)
                    if (p.presentation.isNotBlank()) Text(p.presentation)
                    p.chiffres.forEach { Text(PilotageChiffres.ligne(it), Modifier.testTag("pilotage-chiffre-${it.indicateurCode}")) }
                    HorizontalDivider()
                }
            }
        }
    }
}
