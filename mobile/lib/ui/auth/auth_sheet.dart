/// Sign in / create account bottom sheet, plus the signed-in account summary
/// (email confirmation status, resend, token paste verification, sign out).
library;

import 'package:material_ui/material_ui.dart';

import '../../core/app_services.dart';
import '../../core/auth/auth_service.dart';
import '../../core/i18n/strings.dart';
import '../services_scope.dart';

Future<void> showAuthSheet(BuildContext context,
    {AuthMode mode = AuthMode.login}) {
  final services = ServicesScope.of(context);
  services.auth.openDialog(mode);
  return showModalBottomSheet<void>(
    context: context,
    isScrollControlled: true,
    useSafeArea: true,
    showDragHandle: true,
    builder: (_) => AuthSheet(services: services),
  ).whenComplete(() => services.auth.closeDialog());
}

class AuthSheet extends StatefulWidget {
  const AuthSheet({super.key, required this.services});

  final AppServices services;

  @override
  State<AuthSheet> createState() => _AuthSheetState();
}

class _AuthSheetState extends State<AuthSheet> {
  final _emailController = TextEditingController();
  final _passwordController = TextEditingController();
  final _confirmController = TextEditingController();
  final _nameController = TextEditingController();
  final _tokenController = TextEditingController();
  bool _submitting = false;
  bool _resending = false;
  bool _verifying = false;
  bool _obscurePassword = true;
  String? _error;
  String? _notice;
  bool _showTokenField = false;

  AuthService get _auth => widget.services.auth;

  @override
  void initState() {
    super.initState();
    if (_auth.reauthEmail != null) {
      _emailController.text = _auth.reauthEmail!;
    }
  }

  @override
  void dispose() {
    _emailController.dispose();
    _passwordController.dispose();
    _confirmController.dispose();
    _nameController.dispose();
    _tokenController.dispose();
    super.dispose();
  }

  String? _validate() {
    final i18n = AppServices.i18n;
    final mode = _auth.dialogMode;
    final email = _emailController.text.trim();
    if (email.isEmpty) return i18n.t('auth.errorEmailRequired');
    if (!RegExp(r'^[^@\s]+@[^@\s]+\.[^@\s]+$').hasMatch(email)) {
      return i18n.t('auth.errorEmailInvalid');
    }
    if (_passwordController.text.isEmpty) {
      return i18n.t('auth.errorPasswordRequired');
    }
    if (mode == AuthMode.register) {
      if (_passwordController.text.length < 8) {
        return i18n.t('auth.errorPasswordShort');
      }
      if (_confirmController.text.isEmpty) {
        return i18n.t('auth.errorConfirmPasswordRequired');
      }
      if (_passwordController.text != _confirmController.text) {
        return i18n.t('auth.errorPasswordMismatch');
      }
    }
    return null;
  }

  Future<void> _submit() async {
    final i18n = AppServices.i18n;
    final error = _validate();
    if (error != null) {
      setState(() => _error = error);
      return;
    }
    setState(() {
      _submitting = true;
      _error = null;
    });
    try {
      if (_auth.dialogMode == AuthMode.register) {
        await _auth.register(
          _emailController.text,
          _passwordController.text,
          _nameController.text,
        );
      } else {
        await _auth.login(_emailController.text, _passwordController.text);
      }
      if (mounted) Navigator.of(context).pop();
    } catch (caught) {
      setState(() => _error = _auth.errorMessage(caught, i18n.t));
    } finally {
      if (mounted) setState(() => _submitting = false);
    }
  }

  Future<void> _resend() async {
    final i18n = AppServices.i18n;
    setState(() => _resending = true);
    try {
      await _auth.resendVerification();
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text(i18n.t('auth.verificationResent'))),
        );
      }
    } catch (caught) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
              content: Text(_auth.verificationErrorMessage(caught, i18n.t))),
        );
      }
    } finally {
      if (mounted) setState(() => _resending = false);
    }
  }

  Future<void> _verifyToken() async {
    final i18n = AppServices.i18n;
    setState(() => _verifying = true);
    try {
      await _auth.verifyEmail(_tokenController.text);
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text(i18n.t('auth.verifyEmailSuccessBody'))),
        );
        setState(() => _showTokenField = false);
      }
    } catch (caught) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
              content: Text(_auth.verificationErrorMessage(caught, i18n.t))),
        );
      }
    } finally {
      if (mounted) setState(() => _verifying = false);
    }
  }

  Future<void> _signOut() async {
    final i18n = AppServices.i18n;
    final store = widget.services.store;
    if (store.outboxCount > 0) {
      setState(() => _notice = i18n
          .t('auth.errorSignOutPending', {'count': '${store.outboxCount}'}));
      return;
    }
    await _auth.logout();
    if (mounted) Navigator.of(context).pop();
  }

  @override
  Widget build(BuildContext context) {
    final i18n = AppServices.i18n;
    final theme = Theme.of(context);
    final bottomInset = MediaQuery.of(context).viewInsets.bottom;
    return Padding(
      padding: EdgeInsets.only(bottom: bottomInset),
      child: SingleChildScrollView(
        padding: const EdgeInsets.fromLTRB(24, 0, 24, 24),
        child: ListenableBuilder(
          listenable: _auth,
          builder: (context, _) {
            final user = _auth.user;
            if (user != null) return _buildAccount(i18n, theme);
            return _buildForm(i18n, theme);
          },
        ),
      ),
    );
  }

  Widget _buildForm(I18n i18n, ThemeData theme) {
    final mode = _auth.dialogMode;
    final register = mode == AuthMode.register;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: [
        Text(i18n.t('auth.title'), style: theme.textTheme.headlineSmall),
        const SizedBox(height: 4),
        Text(
          i18n.t('auth.optionalHint'),
          style: theme.textTheme.bodySmall
              ?.copyWith(color: theme.colorScheme.onSurfaceVariant),
        ),
        if (_auth.reauthEmail != null && _auth.reauthEmail!.isNotEmpty) ...[
          const SizedBox(height: 8),
          Container(
            padding: const EdgeInsets.all(12),
            decoration: BoxDecoration(
              color: theme.colorScheme.secondaryContainer,
              borderRadius: BorderRadius.circular(12),
            ),
            child: Text(
                i18n.t('auth.reauthNotice', {'email': _auth.reauthEmail!})),
          ),
        ],
        const SizedBox(height: 16),
        SegmentedButton<AuthMode>(
          segments: [
            ButtonSegment(
                value: AuthMode.login, label: Text(i18n.t('auth.signIn'))),
            ButtonSegment(
                value: AuthMode.register,
                label: Text(i18n.t('auth.createAccount'))),
          ],
          selected: {mode},
          onSelectionChanged: (selection) =>
              _auth.setDialogMode(selection.first),
        ),
        const SizedBox(height: 16),
        if (register) ...[
          TextField(
            controller: _nameController,
            decoration: InputDecoration(
              labelText: i18n.t('auth.nameLabel'),
              hintText: i18n.t('auth.namePlaceholder'),
            ),
          ),
          const SizedBox(height: 12),
        ],
        TextField(
          controller: _emailController,
          keyboardType: TextInputType.emailAddress,
          autofillHints: const [AutofillHints.email],
          decoration: InputDecoration(
            labelText: i18n.t('auth.emailLabel'),
            hintText: i18n.t('auth.emailPlaceholder'),
          ),
        ),
        const SizedBox(height: 12),
        TextField(
          controller: _passwordController,
          obscureText: _obscurePassword,
          autofillHints: [
            register ? AutofillHints.newPassword : AutofillHints.password
          ],
          decoration: InputDecoration(
            labelText: i18n.t('auth.passwordLabel'),
            hintText: register
                ? i18n.t('auth.passwordPlaceholderRegister')
                : i18n.t('auth.passwordPlaceholderSignIn'),
            suffixIcon: IconButton(
              tooltip: _obscurePassword
                  ? i18n.t('auth.showPassword')
                  : i18n.t('auth.hidePassword'),
              icon: Icon(
                  _obscurePassword ? Icons.visibility : Icons.visibility_off),
              onPressed: () =>
                  setState(() => _obscurePassword = !_obscurePassword),
            ),
          ),
        ),
        if (register) ...[
          const SizedBox(height: 12),
          TextField(
            controller: _confirmController,
            obscureText: _obscurePassword,
            decoration: InputDecoration(
              labelText: i18n.t('auth.confirmPasswordLabel'),
              hintText: i18n.t('auth.confirmPasswordPlaceholder'),
            ),
          ),
        ],
        if (_error != null) ...[
          const SizedBox(height: 12),
          Text(_error!, style: TextStyle(color: theme.colorScheme.error)),
        ],
        if (_notice != null) ...[
          const SizedBox(height: 12),
          Text(_notice!, style: TextStyle(color: theme.colorScheme.error)),
        ],
        const SizedBox(height: 16),
        FilledButton(
          onPressed: _submitting ? null : _submit,
          child: Text(
            _submitting
                ? i18n.t('auth.submitting')
                : register
                    ? i18n.t('auth.submitRegister')
                    : i18n.t('auth.submitSignIn'),
          ),
        ),
      ],
    );
  }

  Widget _buildAccount(I18n i18n, ThemeData theme) {
    final user = _auth.user!;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: [
        Text(i18n.t('auth.accountTitle'), style: theme.textTheme.headlineSmall),
        const SizedBox(height: 12),
        Text(user.email, style: theme.textTheme.titleMedium),
        if (user.name?.isNotEmpty == true)
          Text(user.name!, style: theme.textTheme.bodyMedium),
        const SizedBox(height: 12),
        if (!user.emailVerified) ...[
          Text(i18n.t('auth.emailNotVerifiedTitle'),
              style: theme.textTheme.titleSmall),
          const SizedBox(height: 4),
          Text(
            i18n.t('auth.emailNotVerifiedBody'),
            style: theme.textTheme.bodySmall
                ?.copyWith(color: theme.colorScheme.onSurfaceVariant),
          ),
          const SizedBox(height: 12),
          FilledButton.tonal(
            onPressed: _resending ? null : _resend,
            child: Text(_resending
                ? i18n.t('auth.resendingVerification')
                : i18n.t('auth.resendVerification')),
          ),
          const SizedBox(height: 8),
          TextButton.icon(
            onPressed: () => setState(() => _showTokenField = !_showTokenField),
            icon: const Icon(Icons.key, size: 18),
            label: Text(i18n.t('auth.verifyTokenSubmit')),
          ),
          if (_showTokenField) ...[
            TextField(
              controller: _tokenController,
              decoration: InputDecoration(
                labelText: i18n.t('auth.verifyTokenLabel'),
                hintText: i18n.t('auth.verifyTokenPlaceholder'),
                helperText: i18n.t('auth.verifyTokenHint'),
              ),
            ),
            const SizedBox(height: 8),
            FilledButton(
              onPressed: _verifying ? null : _verifyToken,
              child: Text(i18n.t('auth.verifyTokenSubmit')),
            ),
          ],
        ] else
          Text(
            i18n.t('auth.emailVerified'),
            style: theme.textTheme.bodyMedium
                ?.copyWith(color: theme.colorScheme.primary),
          ),
        const SizedBox(height: 16),
        OutlinedButton(
          onPressed: _signOut,
          child: Text(i18n.t('auth.signOut')),
        ),
      ],
    );
  }
}
