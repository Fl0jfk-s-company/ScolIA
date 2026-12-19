package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertIs
import kotlin.test.assertNull
import kotlin.test.assertTrue

class ParcoursInvitationTest {
    private val jeton = "ab01".repeat(24)
    private val mdp = "motdepasse-long-1"

    private fun apercu(existante: Boolean, canal: String) =
        InvitationAgentApercu("e1", canal, "enseignant", "2027-03-01T00:00:00Z", existante, false)

    @Test
    fun jeton_de_forme_exacte() {
        assertTrue(ParcoursInvitation.jetonValide(jeton))
        assertTrue(ParcoursInvitation.jetonValide(" $jeton "))
        assertFalse(ParcoursInvitation.jetonValide(null))
        assertFalse(ParcoursInvitation.jetonValide(jeton.take(95)))
        assertFalse(ParcoursInvitation.jetonValide(jeton.uppercase()))
        assertFalse(ParcoursInvitation.jetonValide("g".repeat(96)))
        // Un code d'invitation de famille (8 à 128 caractères libres) n'est pas un jeton d'agent.
        assertFalse(ParcoursInvitation.jetonValide("AbCdEf123456"))
    }

    @Test
    fun parcours_selon_l_apercu() {
        assertEquals(ParcoursInvitation.Parcours.Rattacher, ParcoursInvitation.parcours(apercu(true, "email")))
        assertEquals(ParcoursInvitation.Parcours.Rattacher, ParcoursInvitation.parcours(apercu(true, "qr")))
        assertEquals(ParcoursInvitation.Parcours.Creer(false), ParcoursInvitation.parcours(apercu(false, "email")))
        assertEquals(ParcoursInvitation.Parcours.Creer(true), ParcoursInvitation.parcours(apercu(false, "qr")))
    }

    @Test
    fun creation_par_e_mail() {
        val s = assertIs<ParcoursInvitation.Saisie.Ok>(ParcoursInvitation.saisieCreation(jeton, false, mdp, mdp, "", ""))
        assertEquals(mdp, s.acceptation.motDePasse)
        assertNull(s.acceptation.email)
        assertFalse(s.acceptation.confirmerRattachement)
        assertIs<ParcoursInvitation.Saisie.Refus>(ParcoursInvitation.saisieCreation(jeton, false, "court", "court", "", ""))
        assertIs<ParcoursInvitation.Saisie.Refus>(ParcoursInvitation.saisieCreation(jeton, false, mdp, mdp + "x", "", ""))
    }

    @Test
    fun creation_par_qr_demande_adresse_et_nom() {
        assertIs<ParcoursInvitation.Saisie.Refus>(ParcoursInvitation.saisieCreation(jeton, true, mdp, mdp, "", "Ada"))
        assertIs<ParcoursInvitation.Saisie.Refus>(ParcoursInvitation.saisieCreation(jeton, true, mdp, mdp, "a@b", "Ada"))
        assertIs<ParcoursInvitation.Saisie.Refus>(ParcoursInvitation.saisieCreation(jeton, true, mdp, mdp, "a@b.fr", "  "))
        val s = assertIs<ParcoursInvitation.Saisie.Ok>(ParcoursInvitation.saisieCreation(jeton, true, mdp, mdp, " a@b.fr ", " Ada "))
        assertEquals("a@b.fr", s.acceptation.email)
        assertEquals("Ada", s.acceptation.nomAffiche)
    }

    @Test
    fun rattachement_confirme_explicitement() {
        val a = ParcoursInvitation.rattachement(jeton)
        assertTrue(a.confirmerRattachement)
        assertNull(a.motDePasse)
    }
}
