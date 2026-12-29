package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

/** « Familles à prévenir » et « Message à tous » (socle 8). */
class EnvoisMobileTest {
    private fun visible(d: DeclarationModule, vararg droits: Droit, profil: Profil = Profil.PERSONNEL) =
        d.visiblePour(ContexteModule(profil, droits.toList(), false, emptySet()))

    @Test
    fun visibilite_selon_les_droits() {
        val voir = Droit("notifications.avis_voir", "etablissement")
        assertEquals(true, visible(FamillesAPrevenir.DECLARATION, voir))
        assertEquals(false, visible(FamillesAPrevenir.DECLARATION, Droit("notifications.avis_voir", "mes_classes")))
        assertEquals(false, visible(FamillesAPrevenir.DECLARATION, voir, profil = Profil.FAMILLE))
        assertEquals(true, visible(MessageATous.DECLARATION, Droit("notifications.diffuser", "etablissement")))
        assertEquals(true, visible(MessageATous.DECLARATION, Droit("notifications.diffusion.valider", "etablissement")))
        assertEquals(false, visible(MessageATous.DECLARATION))
    }

    @Test
    fun saisie_et_gestes() {
        assertEquals("Donnez un titre.", MessageATous.erreur(" ", "x", false, false))
        assertEquals("Écrivez le message.", MessageATous.erreur("t", "", false, false))
        assertEquals("Choisissez la classe.", MessageATous.erreur("t", "x", false, true))
        assertNull(MessageATous.erreur("t", "x", true, true))
        assertEquals(listOf("valider", "annuler"), MessageATous.gestes("en_attente_validation").map { it.first })
        assertEquals(listOf("annuler"), MessageATous.gestes("en_attente_validation", peutValider = false).map { it.first })
        assertEquals(emptyList(), MessageATous.gestes("terminee"))
        assertEquals(listOf(true, true, false), listOf("apercu", "en_attente_validation", "terminee").map(MessageATous::aRelire))
    }

    @Test
    fun fixtures_des_familles_a_prevenir() = runTest {
        ContratModule.verifier(
            "familles_a_prevenir",
            mapOf(
                "bilan" to { c -> assertEquals(9, c.bilanAvis().lues) },
                "a_prevenir" to { c -> assertEquals("Camille Durand", c.famillesAPrevenir().single().destinataire) },
                "resultat" to { c -> c.noterResultatAppel("a", "joint") },
                "sms" to { c -> assertEquals(false, c.smsRecus().single().traite) },
                "traiter" to { c -> c.traiterSms("s") },
            ),
        )
    }

    @Test
    fun fixtures_des_messages_a_tous() = runTest {
        ContratModule.verifier(
            "message_a_tous",
            mapOf(
                "liste" to { c ->
                    val d = c.diffusionsPreparees().single()
                    assertEquals(240, d.nbPersonnes)
                    assertEquals("Le car de 17 h partira à 17 h 30.", d.texte)
                },
                "apercu" to { c -> assertEquals("abc123", c.apercuDiffusion(DemandeDiffusion("t", "x", "etablissement", cible = "familles")).empreinte) },
                "confirmer" to { c -> c.confirmerDiffusion("d", "abc123") },
                "valider" to { c -> c.gesteDiffusion("d", "valider") },
                "suivi" to { c -> assertEquals(true, c.suiviDiffusion("d").relancable) },
                "classes" to { c -> assertEquals("5e B", c.classesPourDiffusion("2026-12-28").single().libelle) },
            ),
        )
    }
}
